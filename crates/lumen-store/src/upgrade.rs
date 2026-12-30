use std::cell::Cell;
use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use lumen_core::{Error, Result};
use rusqlite::backup::{Backup, StepResult};
use rusqlite::{Connection, OpenFlags, Transaction, TransactionBehavior};

use crate::meta::{BUSY_TIMEOUT, MIGRATIONS, SCHEMA, busy, db};

pub(crate) const LATEST: i64 = MIGRATIONS[MIGRATIONS.len() - 1].0;
const COPIES_KEPT: usize = 3;
const SPARE_BYTES: u64 = 64 << 20;
const WAIT_FOR_ANOTHER_UPGRADE: Duration = Duration::from_secs(3600);
const PROGRESS_STEPS: u32 = 10;
const PROGRESS_LOG_EVERY: Duration = Duration::from_secs(2);
const PREFIX: &str = "before-";
const PARTIAL: &str = ".partial";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Waiting,
    Copying(u64),
    Progress(u64),
    Checking,
    Copied,
    Migrated(i64),
}

struct Hooks<'a> {
    free: &'a dyn Fn(&Path) -> std::io::Result<u64>,
    at: &'a dyn Fn(Step),
}

pub(crate) fn version(conn: &Connection) -> Result<i64> {
    conn.query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(db)
}

pub(crate) fn known(version: i64, path: &Path) -> Result<()> {
    if version > LATEST {
        return Err(Error::Invalid(format!(
            "{} was last used by a newer Lumen (schema version {version}, this program knows {LATEST}); \
             install the newer version again. The database was not changed",
            path.display()
        )));
    }
    Ok(())
}

pub(crate) fn refuse_newer(path: &Path) -> Result<()> {
    let found = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(db)
        .and_then(|conn| {
            conn.busy_timeout(BUSY_TIMEOUT).map_err(db)?;
            version(&conn)
        });
    found.map_or(Ok(()), |v| known(v, path))
}

pub(crate) fn run(conn: &Connection, path: &Path) -> Result<()> {
    let logged = Cell::new(Instant::now());
    run_with(
        conn,
        path,
        &Hooks {
            free: &|dir| fs4::available_space(dir),
            at: &|step| match step {
                Step::Waiting => tracing::info!(
                    "the database is in use, probably by another Lumen that upgrades it; waiting"
                ),
                Step::Copying(bytes) => tracing::info!(
                    "the database needs an upgrade; saving a copy of {} MB first",
                    megabytes(bytes)
                ),
                Step::Progress(percent) => {
                    if logged.get().elapsed() >= PROGRESS_LOG_EVERY {
                        logged.set(Instant::now());
                        tracing::info!("{percent}% of the copy is written");
                    }
                }
                Step::Checking => tracing::info!("the copy is written; checking it"),
                Step::Copied => tracing::info!("the copy is saved and checked; upgrading"),
                Step::Migrated(version) => tracing::debug!("applied schema version {version}"),
            },
        },
    )
}

fn run_with(conn: &Connection, path: &Path, hooks: &Hooks) -> Result<()> {
    let tx = begin(conn, hooks)?;
    let old = version(&tx)?;
    known(old, path)?;
    let copy = if old < LATEST && has_tables(&tx)? {
        Some(save_copy(path, old, hooks)?)
    } else {
        None
    };
    let done = apply(tx, old, hooks);
    if let Some(copy) = copy {
        let tidied = match &done {
            Ok(()) => remove_old(&backups(path), Some(&copy)),
            Err(_) => fs::remove_file(&copy).map_err(Error::from),
        };
        if let Err(e) = tidied {
            tracing::warn!("could not remove an old copy of the database: {e}");
        }
    }
    done
}

fn begin<'a>(conn: &'a Connection, hooks: &Hooks) -> Result<Transaction<'a>> {
    let started = Instant::now();
    let mut waiting = false;
    loop {
        let upgrading = version(conn)? < LATEST;
        match Transaction::new_unchecked(conn, TransactionBehavior::Immediate) {
            Err(e) if busy(&e) && upgrading && started.elapsed() < WAIT_FOR_ANOTHER_UPGRADE => {
                if !waiting {
                    waiting = true;
                    (hooks.at)(Step::Waiting);
                }
            }
            done => return done.map_err(db),
        }
    }
}

fn apply(tx: Transaction<'_>, old: i64, hooks: &Hooks) -> Result<()> {
    tx.execute_batch(SCHEMA).map_err(db)?;
    for (target, sql) in MIGRATIONS.iter().filter(|(v, _)| *v > old) {
        tx.execute_batch(sql).map_err(db)?;
        tx.pragma_update(None, "user_version", target).map_err(db)?;
        (hooks.at)(Step::Migrated(*target));
    }
    tx.commit().map_err(db)
}

fn has_tables(conn: &Connection) -> Result<bool> {
    conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type = 'table')",
        [],
        |r| r.get(0),
    )
    .map_err(db)
}

pub(crate) fn backups(path: &Path) -> PathBuf {
    path.parent().unwrap_or(Path::new("")).join("backups")
}

fn save_copy(path: &Path, old: i64, hooks: &Hooks) -> Result<PathBuf> {
    let source = Connection::open(path).map_err(db)?;
    source.busy_timeout(BUSY_TIMEOUT).map_err(db)?;
    let size: i64 = source
        .query_row(
            "SELECT page_count * page_size FROM pragma_page_count, pragma_page_size",
            [],
            |r| r.get(0),
        )
        .map_err(db)?;
    let size = size.unsigned_abs();
    let dir = backups(path);
    fs::create_dir_all(&dir)?;
    sync_entries(path.parent())?;
    remove_partial(&dir)?;
    remove_old(&dir, None)?;
    let need = size + size / 10 + SPARE_BYTES;
    let free = (hooks.free)(&dir)?;
    if free < need {
        return Err(Error::Storage(format!(
            "the database needs an upgrade and is copied first, which needs {} MB of free space, but {} has {} MB; \
             free some space and start again. The database was not changed",
            megabytes(need),
            dir.display(),
            megabytes(free)
        )));
    }
    (hooks.at)(Step::Copying(size));
    let time: String = source
        .query_row(
            "SELECT replace(strftime('%Y%m%dT%H%M%fZ', 'now'), '.', '')",
            [],
            |r| r.get(0),
        )
        .map_err(db)?;
    let name = format!("{PREFIX}{}-{time}.db", env!("CARGO_PKG_VERSION"));
    let partial = dir.join(format!("{name}{PARTIAL}"));
    let copy = dir.join(name);
    let saved = File::create(&partial)
        .and_then(|_| fs::set_permissions(&partial, fs::metadata(path)?.permissions()))
        .map_err(Error::from)
        .and_then(|()| copy_pages(&source, &partial, hooks))
        .and_then(|()| {
            (hooks.at)(Step::Checking);
            check(&partial, old)
        })
        .and_then(|()| {
            OpenOptions::new().write(true).open(&partial)?.sync_all()?;
            fs::rename(&partial, &copy)?;
            sync_entries(Some(&dir))
        });
    if let Err(e) = saved {
        let _ = fs::remove_file(&partial);
        return Err(Error::Storage(format!(
            "the copy before the upgrade could not be saved in {}: {e}. The database was not changed",
            dir.display()
        )));
    }
    (hooks.at)(Step::Copied);
    Ok(copy)
}

fn copy_pages(source: &Connection, dest: &Path, hooks: &Hooks) -> Result<()> {
    let pages: u32 = source
        .query_row("PRAGMA page_count", [], |r| r.get(0))
        .map_err(db)?;
    let per_step = pages.div_ceil(PROGRESS_STEPS).cast_signed();
    let mut dest = Connection::open(dest).map_err(db)?;
    let mut moved = Instant::now();
    let backup = Backup::new(source, &mut dest).map_err(db)?;
    loop {
        match backup.step(per_step).map_err(db)? {
            StepResult::Done => break,
            StepResult::More => {
                moved = Instant::now();
                let left = backup.progress();
                let total = u64::from(left.pagecount.unsigned_abs().max(1));
                let done = total.saturating_sub(left.remaining.unsigned_abs().into());
                (hooks.at)(Step::Progress(done * 100 / total));
            }
            _ if moved.elapsed() < BUSY_TIMEOUT => std::thread::sleep(Duration::from_millis(10)),
            _ => return Err(Error::Storage("the database stayed locked".into())),
        }
    }
    drop(backup);
    dest.execute_batch("PRAGMA journal_mode=DELETE;")
        .map_err(db)
}

fn sync_entries(dir: Option<&Path>) -> Result<()> {
    if cfg!(unix)
        && let Some(dir) = dir.filter(|d| !d.as_os_str().is_empty())
    {
        File::open(dir)?.sync_all()?;
    }
    Ok(())
}

fn check(copy: &Path, old: i64) -> Result<()> {
    let conn = Connection::open_with_flags(copy, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(db)?;
    let found: String = conn
        .query_row("PRAGMA quick_check(1)", [], |r| r.get(0))
        .map_err(db)?;
    if found != "ok" {
        return Err(Error::Storage(format!("the copy is damaged: {found}")));
    }
    if version(&conn)? != old {
        return Err(Error::Storage("the copy has another version".into()));
    }
    Ok(())
}

fn copies(dir: &Path) -> Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(dir)? {
        if let Ok(name) = entry?.file_name().into_string()
            && name.starts_with(PREFIX)
        {
            names.push(name);
        }
    }
    Ok(names)
}

fn remove_partial(dir: &Path) -> Result<()> {
    for name in copies(dir)?.iter().filter(|n| n.contains(PARTIAL)) {
        fs::remove_file(dir.join(name))?;
    }
    Ok(())
}

fn remove_old(dir: &Path, made: Option<&Path>) -> Result<()> {
    let mut names = copies(dir)?;
    names.retain(|n| n.ends_with(".db"));
    let made = made.and_then(Path::file_name).and_then(|n| n.to_str());
    names.sort_by_key(|n| {
        let time = n.rsplit('-').next().unwrap_or_default().to_owned();
        std::cmp::Reverse((Some(n.as_str()) == made, time))
    });
    for name in names.iter().skip(COPIES_KEPT) {
        fs::remove_file(dir.join(name))?;
    }
    Ok(())
}

fn megabytes(bytes: u64) -> u64 {
    bytes.div_ceil(1 << 20)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Store;
    use crate::meta::open;
    use crate::workspace::tests::{dump, older_database};
    use std::cell::RefCell;
    use std::process::{Command, Stdio};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Barrier, mpsc};

    const CHILD_DATABASE: &str = "LUMEN_TEST_UPGRADE_DATABASE";
    const CHILD_STOP: &str = "LUMEN_TEST_UPGRADE_STOP";
    const CHILD_RUNS_ON: &str = "LUMEN_TEST_UPGRADE_RUNS_ON";
    const PLENTY: u64 = 1 << 40;

    fn copies_of(path: &Path) -> Vec<PathBuf> {
        let mut found: Vec<_> = fs::read_dir(backups(path))
            .map(|entries| entries.map(|e| e.unwrap().path()).collect())
            .unwrap_or_default();
        found.sort();
        found
    }

    fn version_of(path: &Path) -> i64 {
        version(&Connection::open(path).unwrap()).unwrap()
    }

    fn journal_mode(path: &Path) -> String {
        Connection::open(path)
            .unwrap()
            .query_row("PRAGMA journal_mode", [], |r| r.get(0))
            .unwrap()
    }

    fn upgrade_with(path: &Path, free: u64, at: &dyn Fn(Step)) -> Result<()> {
        run_with(
            &open(path)?,
            path,
            &Hooks {
                free: &|_| Ok(free),
                at,
            },
        )
    }

    #[test]
    fn the_migrations_are_numbered_without_a_gap() {
        let numbers: Vec<i64> = MIGRATIONS.iter().map(|(number, _)| *number).collect();
        assert_eq!(numbers, (2..=LATEST).collect::<Vec<_>>());
    }

    #[test]
    fn an_older_database_is_copied_before_it_is_changed() {
        let dir = tempfile::tempdir().unwrap();
        let path = older_database(dir.path(), 21);
        let before = dump(&path);
        Store::open(&path).unwrap();
        assert_eq!(version_of(&path), LATEST);
        let copies = copies_of(&path);
        assert_eq!(copies.len(), 1);
        let name = copies[0].file_name().unwrap().to_str().unwrap();
        assert!(name.starts_with(concat!("before-", env!("CARGO_PKG_VERSION"), "-")));
        assert!(name.ends_with("Z.db"));
        assert_eq!(version_of(&copies[0]), 21);
        assert_eq!(dump(&copies[0]), before);
        Store::open(&path).unwrap();
        assert_eq!(copies_of(&path), copies);
    }

    #[test]
    fn a_copy_put_back_opens_and_is_upgraded_again() {
        let dir = tempfile::tempdir().unwrap();
        let path = older_database(dir.path(), 21);
        Store::open(&path).unwrap();
        let again = dir.path().join("again");
        fs::create_dir(&again).unwrap();
        fs::copy(&copies_of(&path)[0], again.join("lumen.db")).unwrap();
        let store = Store::open(&again.join("lumen.db")).unwrap();
        assert_eq!(store.collections().unwrap().len(), 2);
    }

    #[test]
    fn a_database_without_a_version_is_copied_when_it_has_tables() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lumen.db");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(SCHEMA).unwrap();
        drop(conn);
        Store::open(&path).unwrap();
        assert_eq!(copies_of(&path).len(), 1);
    }

    #[test]
    fn a_new_database_makes_no_copy() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lumen.db");
        Store::open(&path).unwrap();
        fs::write(dir.path().join("empty.db"), "").unwrap();
        Store::open(&dir.path().join("empty.db")).unwrap();
        assert_eq!(version_of(&path), LATEST);
        assert!(!backups(&path).exists());
    }

    #[test]
    fn a_newer_database_is_refused_and_not_changed() {
        let dir = tempfile::tempdir().unwrap();
        let path = older_database(dir.path(), 21);
        Connection::open(&path)
            .unwrap()
            .pragma_update(None, "user_version", LATEST + 1)
            .unwrap();
        let before = fs::read(&path).unwrap();
        for opened in [Store::open(&path), Store::open_read_only(&path)] {
            let message = opened.err().unwrap().to_string();
            assert!(message.contains("newer Lumen"), "{message}");
            assert!(message.contains(&format!("{}", LATEST + 1)), "{message}");
        }
        assert_eq!(fs::read(&path).unwrap(), before);
        assert!(!backups(&path).exists());
    }

    #[test]
    fn a_database_that_became_newer_while_waiting_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = older_database(dir.path(), 21);
        let conn = Connection::open(&path).unwrap();
        conn.pragma_update(None, "user_version", LATEST + 1)
            .unwrap();
        let before = dump(&path);
        assert!(matches!(run(&conn, &path), Err(Error::Invalid(_))));
        assert_eq!(dump(&path), before);
    }

    #[test]
    fn without_space_for_the_copy_no_migration_starts() {
        let dir = tempfile::tempdir().unwrap();
        let path = older_database(dir.path(), 21);
        let before = dump(&path);
        let size = fs::metadata(&path).unwrap().len();
        let steps = RefCell::new(Vec::new());
        for free in [0, size, size + SPARE_BYTES] {
            let refused = upgrade_with(&path, free, &|s| steps.borrow_mut().push(s));
            let message = refused.unwrap_err().to_string();
            assert!(message.contains("free some space"), "{message}");
        }
        assert_eq!(*steps.borrow(), []);
        assert_eq!(dump(&path), before);
        assert_eq!(version_of(&path), 21);
        assert_eq!(copies_of(&path), Vec::<PathBuf>::new());
        upgrade_with(&path, size + size / 10 + SPARE_BYTES, &|_| {}).unwrap();
        assert_eq!(version_of(&path), LATEST);
    }

    #[test]
    fn a_copy_that_cannot_be_written_stops_the_upgrade() {
        let dir = tempfile::tempdir().unwrap();
        let path = older_database(dir.path(), 21);
        let before = dump(&path);
        fs::write(backups(&path), "a file in the way").unwrap();
        assert!(upgrade_with(&path, PLENTY, &|_| {}).is_err());
        assert_eq!(dump(&path), before);
        assert_eq!(version_of(&path), 21);
    }

    #[test]
    fn a_copy_that_fails_halfway_is_removed_and_nothing_is_changed() {
        let dir = tempfile::tempdir().unwrap();
        let path = older_database(dir.path(), 21);
        let conn = open(&path).unwrap();
        let root: u16 = conn
            .query_row(
                "SELECT rootpage FROM sqlite_master WHERE name = 'collections'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        drop(conn);
        let mut before = fs::read(&path).unwrap();
        let end = usize::from(root) * 4096;
        before[end - 4096..end].fill(0xff);
        fs::write(&path, &before).unwrap();
        let steps = RefCell::new(Vec::new());
        let failed = upgrade_with(&path, PLENTY, &|s| steps.borrow_mut().push(s));
        let message = failed.unwrap_err().to_string();
        assert!(message.contains("could not be saved"), "{message}");
        assert!(message.contains("was not changed"), "{message}");
        let steps = steps.into_inner();
        assert_eq!(steps.first(), Some(&Step::Copying(before.len() as u64)));
        assert_eq!(steps.last(), Some(&Step::Checking));
        assert_eq!(copies_of(&path), Vec::<PathBuf>::new());
        assert_eq!(fs::read(&path).unwrap(), before);
    }

    #[test]
    fn a_damaged_or_wrong_copy_is_not_accepted() {
        let dir = tempfile::tempdir().unwrap();
        let path = older_database(dir.path(), 21);
        check(&path, 21).unwrap();
        assert!(check(&path, 20).is_err());
        let mut bytes = fs::read(&path).unwrap();
        for byte in &mut bytes[4096..12288] {
            *byte = 0xff;
        }
        let damaged = dir.path().join("damaged.db");
        fs::write(&damaged, bytes).unwrap();
        assert!(check(&damaged, 21).is_err());
    }

    #[test]
    fn a_failed_migration_leaves_the_old_database_and_the_older_copies() {
        let dir = tempfile::tempdir().unwrap();
        let path = older_database(dir.path(), 21);
        Connection::open(&path)
            .unwrap()
            .execute_batch("CREATE TABLE workspaces (wrong INTEGER)")
            .unwrap();
        let before = dump(&path);
        fs::create_dir(backups(&path)).unwrap();
        for day in 1..=3 {
            let name = format!("before-0.1.{day}-2026010{day}T000000000Z.db");
            fs::write(backups(&path).join(name), "").unwrap();
        }
        let older = copies_of(&path);
        for _ in 0..2 {
            assert!(Store::open(&path).is_err());
        }
        assert_eq!(dump(&path), before);
        assert_eq!(version_of(&path), 21);
        assert_eq!(copies_of(&path), older);
    }

    #[test]
    fn the_copy_of_this_upgrade_stays_when_older_copies_are_dated_later() {
        let dir = tempfile::tempdir().unwrap();
        let path = older_database(dir.path(), 21);
        let before = dump(&path);
        fs::create_dir(backups(&path)).unwrap();
        for day in 1..=3 {
            let name = format!("before-0.1.{day}-2999010{day}T000000000Z.db");
            fs::write(backups(&path).join(name), "").unwrap();
        }
        let older = copies_of(&path);
        Store::open(&path).unwrap();
        let mut copies = copies_of(&path);
        assert_eq!(copies.len(), COPIES_KEPT);
        copies.retain(|c| !older.contains(c));
        assert_eq!(copies.len(), 1);
        assert_eq!(dump(&copies[0]), before);
    }

    #[test]
    fn a_waiting_process_goes_on_when_the_upgrade_ends_and_the_database_is_busy_again() {
        let dir = tempfile::tempdir().unwrap();
        let path = older_database(dir.path(), 21);
        let other = open(&path).unwrap();
        other.execute_batch("BEGIN IMMEDIATE").unwrap();
        let shared = &path;
        std::thread::scope(|scope| {
            let waiting = scope.spawn(move || upgrade_with(shared, PLENTY, &|_| {}));
            std::thread::sleep(Duration::from_secs(1));
            other
                .execute_batch(&format!(
                    "PRAGMA user_version = {LATEST}; COMMIT; BEGIN IMMEDIATE"
                ))
                .unwrap();
            std::thread::sleep(BUSY_TIMEOUT + Duration::from_secs(1));
            other.execute_batch("COMMIT").unwrap();
            waiting.join().unwrap().unwrap();
        });
    }

    #[test]
    fn a_disk_that_fills_during_the_migration_leaves_the_old_database() {
        let dir = tempfile::tempdir().unwrap();
        let path = older_database(dir.path(), 11);
        let before = dump(&path);
        let conn = open(&path).unwrap();
        let pages: i64 = conn
            .query_row("PRAGMA page_count", [], |r| r.get(0))
            .unwrap();
        conn.query_row(&format!("PRAGMA max_page_count = {pages}"), [], |_| Ok(()))
            .unwrap();
        let failed = run(&conn, &path);
        assert!(failed.unwrap_err().to_string().contains("full"));
        drop(conn);
        assert_eq!(version_of(&path), 11);
        assert_eq!(dump(&path), before);
        assert_eq!(copies_of(&path), Vec::<PathBuf>::new());
    }

    #[test]
    fn the_copy_reports_its_progress() {
        let dir = tempfile::tempdir().unwrap();
        let path = older_database(dir.path(), 21);
        let steps = RefCell::new(Vec::new());
        upgrade_with(&path, PLENTY, &|s| steps.borrow_mut().push(s)).unwrap();
        let steps = steps.into_inner();
        let percents: Vec<u64> = steps
            .iter()
            .filter_map(|s| match s {
                Step::Progress(percent) => Some(*percent),
                _ => None,
            })
            .collect();
        assert!(percents.len() >= 5, "{steps:?}");
        assert!(percents.is_sorted_by(|a, b| a < b), "{percents:?}");
        assert!(percents.iter().all(|p| (1..100).contains(p)));
        let checking = steps.iter().position(|s| *s == Step::Checking).unwrap();
        assert_eq!(steps[checking + 1], Step::Copied);
    }

    #[test]
    fn the_last_three_copies_are_kept_and_other_files_stay() {
        let dir = tempfile::tempdir().unwrap();
        let path = older_database(dir.path(), 21);
        let folder = backups(&path);
        fs::create_dir(&folder).unwrap();
        for name in [
            "before-0.9.0-20260101T000000000Z.db",
            "before-0.10.0-20260201T000000000Z.db",
            "before-0.2.0-20260301T000000000Z.db",
            "before-0.2.0-20260301T000000001Z.db.partial",
            "before-0.2.0-20260301T000000001Z.db.partial-journal",
            "mine.db",
        ] {
            fs::write(folder.join(name), "").unwrap();
        }
        Store::open(&path).unwrap();
        let names: Vec<_> = copies_of(&path)
            .iter()
            .map(|p| p.file_name().unwrap().to_str().unwrap().to_owned())
            .collect();
        assert_eq!(names.len(), 4, "{names:?}");
        assert!(names.contains(&"mine.db".to_owned()));
        assert!(names.contains(&"before-0.10.0-20260201T000000000Z.db".to_owned()));
        assert!(names.contains(&"before-0.2.0-20260301T000000000Z.db".to_owned()));
    }

    #[test]
    fn processes_that_open_one_old_database_together_make_one_copy() {
        for _ in 0..5 {
            let dir = tempfile::tempdir().unwrap();
            let path = older_database(dir.path(), 21);
            let before = dump(&path);
            let barrier = Barrier::new(8);
            std::thread::scope(|scope| {
                for _ in 0..8 {
                    scope.spawn(|| {
                        barrier.wait();
                        Store::open(&path).unwrap();
                    });
                }
            });
            let copies = copies_of(&path);
            assert_eq!(copies.len(), 1);
            assert_eq!(dump(&copies[0]), before);
            assert_eq!(version_of(&path), LATEST);
        }
    }

    #[test]
    fn a_second_process_waits_while_a_restored_backup_is_copied() {
        let dir = tempfile::tempdir().unwrap();
        let original = older_database(dir.path(), 21);
        let path = dir.path().join("restored").join("lumen.db");
        fs::create_dir(path.parent().unwrap()).unwrap();
        Connection::open(&original)
            .unwrap()
            .execute("VACUUM INTO ?1", [path.to_str().unwrap()])
            .unwrap();
        assert_eq!(journal_mode(&path), "delete");
        let (started, copying) = mpsc::channel();
        let (waits, waiting) = mpsc::channel();
        let shared = &path;
        std::thread::scope(|scope| {
            scope.spawn(move || {
                upgrade_with(shared, PLENTY, &|step| {
                    if matches!(step, Step::Copying(_)) {
                        started.send(()).unwrap();
                        waiting.recv_timeout(Duration::from_secs(120)).unwrap();
                    }
                })
                .unwrap();
            });
            copying.recv().unwrap();
            let steps = RefCell::new(Vec::new());
            upgrade_with(&path, PLENTY, &|s| {
                steps.borrow_mut().push(s);
                if s == Step::Waiting {
                    waits.send(()).unwrap();
                }
            })
            .unwrap();
            assert_eq!(*steps.borrow(), [Step::Waiting]);
        });
        assert_eq!(version_of(&path), LATEST);
        assert_eq!(copies_of(&path).len(), 1);
    }

    #[test]
    fn child_that_is_stopped() {
        let (Ok(path), Ok(stop)) = (std::env::var(CHILD_DATABASE), std::env::var(CHILD_STOP))
        else {
            return;
        };
        let stop: usize = stop.parse().unwrap();
        let seen = AtomicUsize::new(0);
        let held = std::env::var_os(CHILD_RUNS_ON).is_none();
        let _ = upgrade_with(Path::new(&path), PLENTY, &|_| {
            if seen.fetch_add(1, Ordering::SeqCst) == stop {
                fs::write(Path::new(&path).with_extension("reached"), "").unwrap();
                if held {
                    std::thread::sleep(Duration::from_secs(60));
                }
            }
        });
    }

    fn killed_at(path: &Path, stop: usize, runs_on_for: Option<Duration>) {
        let reached = path.with_extension("reached");
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args(["--exact", "upgrade::tests::child_that_is_stopped"])
            .env(CHILD_DATABASE, path)
            .env(CHILD_STOP, stop.to_string())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if runs_on_for.is_some() {
            command.env(CHILD_RUNS_ON, "1");
        }
        let mut child = command.spawn().unwrap();
        while !reached.exists() {
            let ended = child.try_wait().unwrap().is_some();
            assert!(!ended || reached.exists(), "ended before step {stop}");
            std::thread::sleep(Duration::from_millis(1));
        }
        std::thread::sleep(runs_on_for.unwrap_or_default());
        child.kill().unwrap();
        child.wait().unwrap();
        fs::remove_file(reached).unwrap();
    }

    fn steps_of_an_upgrade(from: i64) -> usize {
        let dir = tempfile::tempdir().unwrap();
        let path = older_database(dir.path(), from);
        let steps = AtomicUsize::new(0);
        upgrade_with(&path, PLENTY, &|_| {
            steps.fetch_add(1, Ordering::SeqCst);
        })
        .unwrap();
        steps.into_inner()
    }

    #[test]
    fn fifty_forced_stops_during_an_upgrade_from_0_1_2_lose_nothing() {
        const RELEASE_0_1_2: i64 = 9;
        const HELD_STOPS: usize = 45;
        let steps = steps_of_an_upgrade(RELEASE_0_1_2);
        assert!(
            steps <= HELD_STOPS,
            "{steps} steps do not fit in the held stops"
        );
        for attempt in 0..50 {
            let dir = tempfile::tempdir().unwrap();
            let path = older_database(dir.path(), RELEASE_0_1_2);
            let before = dump(&path);
            if attempt < HELD_STOPS {
                killed_at(&path, attempt % steps, None);
                assert_eq!(version_of(&path), RELEASE_0_1_2, "stop {attempt}");
            } else {
                let stop = if attempt % 2 == 0 { 0 } else { steps - 1 };
                let delay = Duration::from_micros(700 * (attempt - HELD_STOPS) as u64);
                killed_at(&path, stop, Some(delay));
            }
            let stopped_at = version_of(&path);
            assert!(
                stopped_at == RELEASE_0_1_2 || stopped_at == LATEST,
                "stop {attempt} left version {stopped_at}"
            );
            if stopped_at == RELEASE_0_1_2 {
                assert_eq!(dump(&path), before, "stop {attempt}");
            }
            let store = Store::open(&path).unwrap();
            assert_eq!(store.collections().unwrap().len(), 2, "stop {attempt}");
            drop(store);
            assert_eq!(version_of(&path), LATEST);
            let sound: String = Connection::open(&path)
                .unwrap()
                .query_row("PRAGMA integrity_check", [], |r| r.get(0))
                .unwrap();
            assert_eq!(sound, "ok", "stop {attempt}");
            let whole: Vec<_> = copies_of(&path)
                .into_iter()
                .filter(|c| c.extension().is_some_and(|e| e == "db"))
                .collect();
            assert!(!whole.is_empty(), "stop {attempt}");
            for copy in whole {
                assert_eq!(dump(&copy), before, "stop {attempt}");
            }
        }
    }

    #[test]
    fn processes_killed_again_and_again_do_not_fill_the_disk() {
        let dir = tempfile::tempdir().unwrap();
        let path = older_database(dir.path(), 21);
        let before = dump(&path);
        let copied = steps_of_an_upgrade(21) - 2;
        for _ in 0..6 {
            killed_at(&path, copied, None);
        }
        assert_eq!(dump(&path), before);
        assert_eq!(copies_of(&path).len(), COPIES_KEPT + 1);
        Store::open(&path).unwrap();
        assert_eq!(copies_of(&path).len(), COPIES_KEPT);
    }

    #[test]
    #[ignore = "writes about 3 GB; run by hand to measure a big database"]
    fn a_database_of_one_gigabyte_is_copied_and_upgraded() {
        let dir = tempfile::tempdir().unwrap();
        let path = older_database(dir.path(), 21);
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE filler (body BLOB);
             WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 262144)
             INSERT INTO filler SELECT randomblob(4000) FROM n;",
        )
        .unwrap();
        drop(conn);
        let started = Instant::now();
        let at = |step| println!("{step:?} after {:?}", started.elapsed());
        upgrade_with(&path, PLENTY, &at).unwrap();
        println!("done after {:?}", started.elapsed());
        assert_eq!(version_of(&path), LATEST);
    }
}
