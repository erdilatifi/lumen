use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use lumen_core::temporal::{iso_time, parse_time};
use lumen_core::{Error, Result, now_ms};
use lumen_store::Store;

use crate::engine::Engine;
use crate::proxy::gate::TOKEN_FILE;
use crate::restore;
use crate::share::KEY_FILE;

const KEPT: usize = 7;
const CHECK_EVERY: Duration = Duration::from_secs(600);
const LEASE: &str = "backup";
const LEASE_MS: i64 = 60_000;
const PREFIX: &str = "lumen-";
const PARTIAL: &str = "partial";
const NOT_COPIED: [&str; 5] = [
    "lumen.db",
    "lumen.db-wal",
    "lumen.db-shm",
    "backups",
    "owners",
];
const KEYS_AND_SCRATCH: [&str; 3] = [KEY_FILE, TOKEN_FILE, "scratch"];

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
    snapshot(store, data_dir, dest, &|name| listed(&NOT_COPIED, name))
}

pub fn export(store: &Store, data_dir: &Path, folder: &Path, now: i64) -> Result<PathBuf> {
    if !folder.is_absolute() {
        return Err(Error::Invalid("give the full path of the folder".into()));
    }
    let target = folder.join(format!("{PREFIX}export-{}", stamp(now)));
    if !save(store, data_dir, &target)? {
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
        .filter(|path| is_daily(path) && path.extension().is_none())
        .collect();
    days.sort();
    days.reverse();
    days
}

pub(crate) fn stamp(now: i64) -> String {
    iso_time(now)[..19].replace(':', "-")
}

fn is_daily(path: &Path) -> bool {
    path.is_dir()
        && path
            .file_stem()
            .and_then(OsStr::to_str)
            .and_then(|stem| stem.strip_prefix(PREFIX))
            .is_some_and(|day| day.len() == 10 && parse_time(day).is_some())
}

pub fn copy_tree(from: &Path, to: &Path, skip: &dyn Fn(&OsStr) -> bool) -> Result<u64> {
    fs::create_dir_all(to)?;
    let mut files = 0;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name();
        if skip(&name) {
            continue;
        }
        let target = to.join(&name);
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
    let target = dir.join(format!("{PREFIX}{}", &iso_time(now)[..10]));
    if target.exists() {
        return Ok(None);
    }
    let owner = lumen_store::new_id();
    let _alive = store.hold(&owner);
    if !store.try_lease(LEASE, &owner, now, LEASE_MS)? {
        return Ok(None);
    }
    let saved = save(store, data_dir, &target);
    store.release_lease(LEASE, &owner)?;
    let saved = saved?;
    if saved {
        prune(dir)?;
    }
    Ok(saved.then_some(target))
}

fn save(store: &Store, data_dir: &Path, target: &Path) -> Result<bool> {
    let indexes = index_dirs(data_dir)?;
    let Some(_locks) = lock_all(&indexes)? else {
        return Ok(false);
    };
    let partial = target.with_extension(PARTIAL);
    if partial.exists() {
        fs::remove_dir_all(&partial)?;
    }
    let saved = snapshot(store, data_dir, &partial, &|name| {
        listed(&NOT_COPIED, name)
            || listed(&KEYS_AND_SCRATCH, name)
            || Path::new(name).extension() == Some(OsStr::new("lock"))
    })
    .and_then(|_| {
        if index_dirs(data_dir)? != indexes {
            return Err(Error::Invalid(
                "an index was added or removed during the copy".into(),
            ));
        }
        Ok(fs::rename(&partial, target)?)
    });
    if saved.is_err() && partial.exists() {
        fs::remove_dir_all(&partial)?;
    }
    saved.map(|()| true)
}

fn snapshot(
    store: &Store,
    data_dir: &Path,
    dest: &Path,
    skip: &dyn Fn(&OsStr) -> bool,
) -> Result<u64> {
    fs::create_dir_all(dest)?;
    if dest.canonicalize()?.starts_with(data_dir.canonicalize()?) {
        return Err(Error::Invalid(format!(
            "{} is inside the data directory",
            dest.display()
        )));
    }
    store.backup_into(&dest.join("lumen.db"))?;
    copy_tree(data_dir, dest, &|name| skip(name) || restore::owns(name))
}

fn listed(names: &[&str], name: &OsStr) -> bool {
    names.iter().any(|listed| name == OsStr::new(listed))
}

fn index_dirs(data_dir: &Path) -> Result<Vec<PathBuf>> {
    let indexes = data_dir.join("indexes");
    if !indexes.is_dir() {
        return Ok(Vec::new());
    }
    let mut dirs = fs::read_dir(indexes)?
        .map(|entry| Ok(entry?.path()))
        .collect::<Result<Vec<_>>>()?;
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

fn prune(dir: &Path) -> Result<()> {
    let mut days = Vec::new();
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if !is_daily(&path) {
            continue;
        }
        match path.extension() {
            None => days.push(path),
            Some(extension) if extension == PARTIAL => fs::remove_dir_all(path)?,
            Some(_) => {}
        }
    }
    days.sort();
    for old in &days[..days.len().saturating_sub(KEPT)] {
        fs::remove_dir_all(old)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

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
        fs::create_dir_all(setup.saved().join("lumen-2000-01-01.partial")).unwrap();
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
        assert!(!setup.saved().exists());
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
    fn an_export_holds_everything_but_keys_and_earlier_restores() {
        let setup = Setup::new();
        fs::write(setup.data().join(KEY_FILE), "secret").unwrap();
        fs::create_dir_all(setup.data().join("before-restore-x")).unwrap();
        let path = export(&setup.store, &setup.data(), &setup.saved(), NOW).unwrap();
        assert_eq!(path, setup.saved().join("lumen-export-2024-10-04T00-00-00"));
        assert!(path.join("lumen.db").is_file());
        assert!(path.join("indexes/one/vectors.f32").is_file());
        assert!(!path.join(KEY_FILE).exists());
        assert!(!path.join("before-restore-x").exists());
        assert!(saved(&setup.saved()).is_empty());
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
    fn a_folder_inside_the_data_directory_is_refused() {
        let setup = Setup::new();
        let inside = setup.data().join("saved");
        let error = daily(&setup.store, &setup.data(), &inside, NOW).unwrap_err();
        assert!(
            error.to_string().contains("inside the data directory"),
            "{error}"
        );
        assert_eq!(fs::read_dir(inside).unwrap().count(), 0);
    }
}
