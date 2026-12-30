use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use lumen_core::temporal::{iso_time, parse_time};
use lumen_core::{Error, Result, now_ms};
use lumen_store::Store;

use crate::engine::Engine;
use crate::restore;

pub(crate) const KEPT: usize = 7;
const CHECK_EVERY: Duration = Duration::from_secs(600);
const LEASE: &str = "backup";
const LEASE_MS: i64 = 60_000;
const PREFIX: &str = "lumen-";
const PARTIAL: &str = "partial";
pub const MARKER: &str = "lumen-daily-backup";
const NOT_COPIED: [&str; 5] = [
    "lumen.db",
    "lumen.db-wal",
    "lumen.db-shm",
    "backups",
    "owners",
];
const SAVED_DAILY: [&str; 3] = ["indexes", "calibration.json", "calibrations.json"];

pub fn folder() -> Option<PathBuf> {
    std::env::var_os("LUMEN_BACKUP_DIR")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
}

pub fn spawn(engine: Arc<Engine>, dir: PathBuf) {
    tokio::spawn(async move {
        loop {
            let (engine, dir) = (engine.clone(), dir.clone());
            let saved = tokio::task::spawn_blocking(move || {
                daily(&engine.store, &engine.config.data_dir, &dir, now_ms())
            })
            .await;
            match saved {
                Ok(Ok(Some(path))) => tracing::info!(path = %path.display(), "daily backup saved"),
                Ok(Ok(None)) => {}
                Ok(Err(error)) => tracing::warn!(%error, "daily backup failed"),
                Err(error) => tracing::warn!(%error, "daily backup failed"),
            }
            tokio::time::sleep(CHECK_EVERY).await;
        }
    });
}

pub fn copy(store: &Store, data_dir: &Path, dest: &Path) -> Result<u64> {
    snapshot(store, data_dir, dest, &|path| {
        path.parent() == Some(data_dir) && (listed(&NOT_COPIED, path) || restore::owns(path))
    })
}

pub fn export(store: &Store, data_dir: &Path, folder: &Path, now: i64) -> Result<PathBuf> {
    if !folder.is_absolute() {
        return Err(Error::Invalid("give the full path of the folder".into()));
    }
    let source = source_of(data_dir, folder)?;
    let target = folder.join(format!("{PREFIX}export-{}", stamp(now)));
    if !save(store, data_dir, &source, &target)? {
        return Err(Error::Invalid(
            "an index is being written; try again when indexing has finished".into(),
        ));
    }
    Ok(target)
}

pub fn saved(dir: &Path) -> Vec<PathBuf> {
    let mut days: Vec<_> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| dated(path) && path.extension().is_none() && path.join(MARKER).is_file())
        .collect();
    days.sort();
    days.reverse();
    days
}

pub(crate) fn stamp(now: i64) -> String {
    iso_time(now)[..19].replace(':', "-")
}

fn dated(path: &Path) -> bool {
    path.file_stem()
        .and_then(OsStr::to_str)
        .and_then(|stem| stem.strip_prefix(PREFIX))
        .is_some_and(|day| day.len() == 10 && parse_time(day).is_some())
}

fn source_of(data_dir: &Path, dir: &Path) -> Result<String> {
    fs::create_dir_all(dir)?;
    let data = data_dir.canonicalize()?;
    if dir.canonicalize()?.starts_with(&data) {
        return Err(inside_data(dir));
    }
    Ok(data.to_string_lossy().into_owned())
}

pub fn copy_tree(from: &Path, to: &Path, skip: &dyn Fn(&Path) -> bool) -> Result<u64> {
    fs::create_dir_all(to)?;
    let mut files = 0;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        if skip(&entry.path()) {
            continue;
        }
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            files += copy_tree(&entry.path(), &target, skip)?;
        } else {
            fs::copy(entry.path(), &target)
                .map_err(|e| Error::Invalid(format!("copy {}: {e}", entry.path().display())))?;
            files += 1;
        }
    }
    Ok(files)
}

fn daily(store: &Store, data_dir: &Path, dir: &Path, now: i64) -> Result<Option<PathBuf>> {
    let source = source_of(data_dir, dir)?;
    let target = dir.join(format!("{PREFIX}{}", &iso_time(now)[..10]));
    if target.exists() {
        return if made_from(&target, &source) {
            Ok(None)
        } else {
            Err(in_the_way(&target))
        };
    }
    let owner = lumen_store::new_id();
    let _alive = store.hold(&owner);
    if !store.try_lease(LEASE, &owner, now, LEASE_MS)? {
        return Ok(None);
    }
    let saved =
        remove_unfinished(dir, &source).and_then(|()| save(store, data_dir, &source, &target));
    store.release_lease(LEASE, &owner)?;
    let saved = saved?;
    if saved {
        prune(dir, &source, &target)?;
    }
    Ok(saved.then_some(target))
}

fn save(store: &Store, data_dir: &Path, source: &str, target: &Path) -> Result<bool> {
    let indexes = index_dirs(data_dir)?;
    let Some(_locks) = lock_all(&indexes)? else {
        return Ok(false);
    };
    let partial = target.with_extension(PARTIAL);
    fs::create_dir_all(&partial)?;
    if fs::read_dir(&partial)?.next().is_some() {
        return Err(in_the_way(&partial));
    }
    let saved = fill(store, data_dir, source, &partial).and_then(|()| {
        if index_dirs(data_dir)? != indexes {
            return Err(Error::Invalid(
                "an index was added or removed during the copy".into(),
            ));
        }
        Ok(fs::rename(&partial, target)?)
    });
    if saved.is_err() {
        fs::remove_dir_all(&partial)?;
    }
    saved.map(|()| true)
}

fn fill(store: &Store, data_dir: &Path, source: &str, dest: &Path) -> Result<()> {
    fs::write(dest.join(MARKER), source)?;
    store.backup_into(&dest.join("lumen.db"))?;
    for name in SAVED_DAILY {
        let from = data_dir.join(name);
        if from.is_dir() {
            copy_tree(&from, &dest.join(name), &|path| {
                path.extension() == Some(OsStr::new("lock"))
            })?;
        } else if from.is_file() {
            fs::copy(&from, dest.join(name))?;
        }
    }
    flush_to_disk(dest)
}

fn flush_to_disk(path: &Path) -> Result<()> {
    if path.is_dir() {
        for entry in fs::read_dir(path)? {
            flush_to_disk(&entry?.path())?;
        }
    } else if !fs::metadata(path)?.permissions().readonly() {
        OpenOptions::new().write(true).open(path)?.sync_all()?;
    }
    Ok(())
}

fn inside_data(dir: &Path) -> Error {
    Error::Invalid(format!("{} is inside the data directory", dir.display()))
}

fn in_the_way(path: &Path) -> Error {
    Error::Invalid(format!(
        "{} was not made by the daily backup of this data directory, so nothing was saved",
        path.display()
    ))
}

fn snapshot(
    store: &Store,
    data_dir: &Path,
    dest: &Path,
    skip: &dyn Fn(&Path) -> bool,
) -> Result<u64> {
    fs::create_dir_all(dest)?;
    if dest.canonicalize()?.starts_with(data_dir.canonicalize()?) {
        return Err(inside_data(dest));
    }
    store.backup_into(&dest.join("lumen.db"))?;
    copy_tree(data_dir, dest, skip)
}

fn listed(names: &[&str], path: &Path) -> bool {
    names
        .iter()
        .any(|name| path.file_name() == Some(OsStr::new(name)))
}

fn index_dirs(data_dir: &Path) -> Result<Vec<PathBuf>> {
    let indexes = data_dir.join("indexes");
    if !indexes.is_dir() {
        return Ok(Vec::new());
    }
    let mut dirs = fs::read_dir(indexes)?
        .map(|entry| Ok(entry?.path()))
        .collect::<Result<Vec<_>>>()?;
    dirs.retain(|path| path.is_dir());
    dirs.sort();
    Ok(dirs)
}

fn lock_all(indexes: &[PathBuf]) -> Result<Option<Vec<File>>> {
    let mut locks = Vec::with_capacity(indexes.len());
    for dir in indexes {
        let lock = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(dir.join("write.lock"))?;
        match lock.try_lock() {
            Ok(()) => locks.push(lock),
            Err(TryLockError::WouldBlock) => return Ok(None),
            Err(TryLockError::Error(e)) => return Err(e.into()),
        }
    }
    Ok(Some(locks))
}

pub(crate) fn still_holding(data_dir: &Path, dir: &Path) -> Result<usize> {
    Ok(holding(data_dir, dir)?.len())
}

pub(crate) fn holding(data_dir: &Path, dir: &Path) -> Result<Vec<PathBuf>> {
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let source = data_dir.canonicalize()?.to_string_lossy().into_owned();
    let mut copies = own_folders(dir, &source)?;
    copies.sort_by(|a, b| b.file_name().cmp(&a.file_name()));
    Ok(copies)
}

fn made_from(path: &Path, source: &str) -> bool {
    fs::read_to_string(path.join(MARKER)).is_ok_and(|marker| marker == source)
}

fn own_folders(dir: &Path, source: &str) -> Result<Vec<PathBuf>> {
    let mut own = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if dated(&path) && entry.file_type()?.is_dir() && made_from(&path, source) {
            own.push(path);
        }
    }
    Ok(own)
}

fn remove_unfinished(dir: &Path, source: &str) -> Result<()> {
    for path in own_folders(dir, source)? {
        if path.extension() == Some(OsStr::new(PARTIAL)) {
            fs::remove_dir_all(path)?;
        }
    }
    Ok(())
}

fn prune(dir: &Path, source: &str, just_saved: &Path) -> Result<()> {
    let mut older = own_folders(dir, source)?;
    older.retain(|path| path.extension().is_none() && path != just_saved);
    older.sort();
    for old in &older[..older.len().saturating_sub(KEPT - 1)] {
        fs::remove_dir_all(old)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::share::KEY_FILE;

    const DAY_MS: i64 = 86_400_000;
    const NOW: i64 = 20_000 * DAY_MS;

    struct Setup {
        root: tempfile::TempDir,
        store: Store,
    }

    impl Setup {
        fn new() -> Self {
            let root = tempfile::tempdir().unwrap();
            let index = root.path().join("data").join("indexes").join("one");
            fs::create_dir_all(&index).unwrap();
            fs::write(index.join("vectors.f32"), "v").unwrap();
            let store = Store::open(&root.path().join("data").join("lumen.db")).unwrap();
            Self { root, store }
        }

        fn data(&self) -> PathBuf {
            self.root.path().join("data")
        }

        fn saved(&self) -> PathBuf {
            self.root.path().join("saved")
        }

        fn daily(&self, now: i64) -> Result<Option<PathBuf>> {
            daily(&self.store, &self.data(), &self.saved(), now)
        }

        fn names(&self) -> Vec<String> {
            let mut names: Vec<_> = fs::read_dir(self.saved())
                .unwrap()
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        }
    }

    #[test]
    fn one_backup_is_saved_for_each_day() {
        let setup = Setup::new();
        let first = setup.daily(NOW).unwrap().unwrap();
        assert_eq!(first, setup.saved().join("lumen-2024-10-04"));
        assert!(first.join("indexes/one/vectors.f32").is_file());
        assert!(!first.join("indexes/one/write.lock").exists());
        assert_eq!(setup.daily(NOW + DAY_MS / 2).unwrap(), None);
        assert!(setup.daily(NOW + DAY_MS).unwrap().is_some());
    }

    #[test]
    fn only_the_newest_seven_are_kept_and_other_folders_are_left_alone() {
        let setup = Setup::new();
        fs::create_dir_all(setup.saved().join("photos")).unwrap();
        let unfinished = setup.saved().join("lumen-2000-01-01.partial");
        fs::create_dir_all(&unfinished).unwrap();
        let source = setup.data().canonicalize().unwrap();
        fs::write(unfinished.join(MARKER), source.to_string_lossy().as_bytes()).unwrap();
        for day in 0..9 {
            setup.daily(NOW + day * DAY_MS).unwrap().unwrap();
        }
        let names = setup.names();
        assert_eq!(names.len(), KEPT + 1, "{names:?}");
        assert_eq!(names[0], "lumen-2024-10-06");
        assert_eq!(names[KEPT], "photos");
    }

    #[test]
    fn nothing_is_copied_while_an_index_is_being_written() {
        let setup = Setup::new();
        let writing = File::create(setup.data().join("indexes/one/write.lock")).unwrap();
        writing.lock().unwrap();
        assert_eq!(setup.daily(NOW).unwrap(), None);
        assert!(setup.names().is_empty());
        drop(writing);
        assert!(setup.daily(NOW).unwrap().is_some());
    }

    #[test]
    fn a_second_process_does_not_copy_at_the_same_time() {
        let setup = Setup::new();
        let _alive = setup.store.hold("other");
        assert!(
            setup
                .store
                .try_lease(LEASE, "other", NOW, LEASE_MS)
                .unwrap()
        );
        assert_eq!(setup.daily(NOW).unwrap(), None);
        setup.store.release_lease(LEASE, "other").unwrap();
        assert!(setup.daily(NOW).unwrap().is_some());
    }

    #[test]
    fn folders_it_did_not_make_are_never_removed() {
        let setup = Setup::new();
        let other = Setup::new();
        let theirs = [
            "lumen-2000-01-01",
            "lumen-2000-01-02.partial",
            "lumen-2000-01-03",
        ];
        daily(&other.store, &other.data(), &setup.saved(), 0).unwrap();
        fs::rename(
            setup.saved().join("lumen-1970-01-01"),
            setup.saved().join(theirs[2]),
        )
        .unwrap();
        for name in &theirs[..2] {
            fs::create_dir_all(setup.saved().join(name)).unwrap();
            fs::write(setup.saved().join(name).join("mine"), "m").unwrap();
        }
        for day in 0..9 {
            setup.daily(NOW + day * DAY_MS).unwrap().unwrap();
        }
        let names = setup.names();
        for name in theirs {
            assert!(names.iter().any(|n| n == name), "{name}: {names:?}");
        }
        assert_eq!(names.len(), KEPT + theirs.len(), "{names:?}");
    }

    #[test]
    fn a_folder_in_the_place_of_todays_backup_is_reported_and_kept() {
        for name in ["lumen-2024-10-04", "lumen-2024-10-04.partial"] {
            let setup = Setup::new();
            let mine = setup.saved().join(name).join("mine");
            fs::create_dir_all(mine.parent().unwrap()).unwrap();
            fs::write(&mine, "m").unwrap();
            assert!(setup.daily(NOW).is_err(), "{name}");
            assert!(mine.is_file(), "{name}");
            assert_eq!(setup.names(), [name]);
        }
    }

    #[test]
    fn only_the_database_indexes_and_calibration_are_saved() {
        let setup = Setup::new();
        for name in [".env", "proxy.token.new", "my.token", "share.key.old"] {
            fs::write(setup.data().join(name), "secret").unwrap();
        }
        fs::write(setup.data().join("calibrations.json"), "{}").unwrap();
        let saved = setup.daily(NOW).unwrap().unwrap();
        for name in [".env", "proxy.token.new", "my.token", "share.key.old"] {
            assert!(!saved.join(name).exists(), "{name}");
        }
        assert!(saved.join("lumen.db").is_file());
        assert!(saved.join("calibrations.json").is_file());
    }

    #[test]
    fn a_backup_on_request_leaves_names_out_only_at_the_top() {
        let setup = Setup::new();
        for folder in ["owners", "backups", "notes/owners", "notes/backups"] {
            let folder = setup.data().join(folder);
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join("file"), "x").unwrap();
        }
        copy(&setup.store, &setup.data(), &setup.saved()).unwrap();
        assert!(!setup.saved().join("owners").exists());
        assert!(!setup.saved().join("backups").exists());
        assert!(setup.saved().join("notes/owners/file").is_file());
        assert!(setup.saved().join("notes/backups/file").is_file());
    }

    #[test]
    fn a_backup_on_request_leaves_restore_folders_out_only_at_the_top() {
        let setup = Setup::new();
        for folder in ["before-restore-x", "restore-staged"] {
            for folder in [folder.to_string(), format!("indexes/{folder}")] {
                let folder = setup.data().join(folder);
                fs::create_dir_all(&folder).unwrap();
                fs::write(folder.join("file"), "x").unwrap();
            }
        }
        for lock in ["restore.lock", "indexes/restore.lock"] {
            fs::write(setup.data().join(lock), "").unwrap();
        }
        copy(&setup.store, &setup.data(), &setup.saved()).unwrap();
        assert!(!setup.saved().join("restore.lock").exists());
        assert!(setup.saved().join("indexes/restore.lock").is_file());
        for folder in ["before-restore-x", "restore-staged"] {
            assert!(!setup.saved().join(folder).exists(), "{folder}");
            let nested = setup.saved().join("indexes").join(folder).join("file");
            assert!(nested.is_file(), "{folder}");
        }
    }

    #[test]
    fn a_stray_file_beside_the_indexes_does_not_stop_the_backup() {
        let setup = Setup::new();
        fs::write(setup.data().join("indexes/.DS_Store"), "x").unwrap();
        assert!(setup.daily(NOW).unwrap().is_some());
    }

    #[test]
    fn a_backup_made_with_the_clock_set_back_is_not_removed_at_once() {
        let setup = Setup::new();
        for day in 0..7 {
            setup.daily(NOW + day * DAY_MS).unwrap().unwrap();
        }
        let early = setup.daily(NOW - 100 * DAY_MS).unwrap().unwrap();
        assert!(early.join("lumen.db").is_file());
        assert_eq!(setup.names().len(), KEPT);
    }

    #[test]
    fn an_export_holds_everything_but_keys_and_earlier_restores() {
        let setup = Setup::new();
        fs::write(setup.data().join(KEY_FILE), "secret").unwrap();
        fs::write(setup.data().join("calibration.json"), "{}").unwrap();
        fs::create_dir_all(setup.data().join("before-restore-x")).unwrap();
        let path = export(&setup.store, &setup.data(), &setup.saved(), NOW).unwrap();
        assert_eq!(path, setup.saved().join("lumen-export-2024-10-04T00-00-00"));
        assert!(path.join("lumen.db").is_file());
        assert!(path.join("indexes/one/vectors.f32").is_file());
        assert!(path.join("calibration.json").is_file());
        assert!(!path.join(KEY_FILE).exists());
        assert!(!path.join("before-restore-x").exists());
        assert!(saved(&setup.saved()).is_empty());
    }

    #[test]
    fn only_folders_the_daily_backup_made_are_listed_newest_first() {
        let setup = Setup::new();
        fs::create_dir_all(setup.saved().join("lumen-2000-01-01")).unwrap();
        let first = setup.daily(NOW).unwrap().unwrap();
        let second = setup.daily(NOW + DAY_MS).unwrap().unwrap();
        assert_eq!(saved(&setup.saved()), [second, first]);
    }

    #[test]
    fn an_export_waits_for_indexing_to_finish() {
        let setup = Setup::new();
        let writing = File::create(setup.data().join("indexes/one/write.lock")).unwrap();
        writing.lock().unwrap();
        let error = export(&setup.store, &setup.data(), &setup.saved(), NOW).unwrap_err();
        assert!(error.to_string().contains("being written"), "{error}");
    }

    #[test]
    fn an_export_into_the_data_directory_is_refused() {
        let setup = Setup::new();
        let inside = setup.data().join("saved");
        let error = export(&setup.store, &setup.data(), &inside, NOW).unwrap_err();
        assert!(
            error.to_string().contains("inside the data directory"),
            "{error}"
        );
        assert_eq!(fs::read_dir(inside).unwrap().count(), 0);
    }

    #[test]
    fn a_folder_inside_the_data_directory_is_refused() {
        let setup = Setup::new();
        let inside = setup.data().join("saved");
        let error = daily(&setup.store, &setup.data(), &inside, NOW).unwrap_err();
        assert!(
            error.to_string().contains("inside the data directory"),
            "{error}"
        );
        assert_eq!(fs::read_dir(inside).unwrap().count(), 0);
        assert!(daily(&setup.store, &setup.data(), &setup.data(), NOW).is_err());
        assert!(setup.data().join("indexes/one/vectors.f32").is_file());
    }
}
