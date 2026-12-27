use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use lumen_core::{Error, Result};
use lumen_store::Store;

use crate::backup::{copy_tree, stamp};

const STAGING: &str = "restore-staged.partial";
const STAGED: &str = "restore-staged";
const INCOMING: &str = "restore-incoming";
const DISPLACED: &str = "restore-displaced";
const PREVIOUS: &str = "before-restore-";
const LOCK: &str = "restore.lock";
const FAILURE: &str = "restore-failure.txt";
const DATABASE: &str = "lumen.db";
const RESTORED: [&str; 6] = [
    DATABASE,
    "lumen.db-wal",
    "lumen.db-shm",
    "indexes",
    "calibration.json",
    "calibrations.json",
];

#[derive(Debug)]
pub enum Applied {
    Nothing,
    Restored(Option<PathBuf>),
    Failed(Error),
}

pub(crate) fn owns(path: &Path) -> bool {
    path.file_name()
        .and_then(OsStr::to_str)
        .is_some_and(|name| {
            name == LOCK || name.starts_with("restore-") || name.starts_with(PREVIOUS)
        })
}

pub fn pending(data_dir: &Path) -> bool {
    data_dir.join(STAGED).is_dir() || data_dir.join(INCOMING).is_dir()
}

pub fn failure(data_dir: &Path) -> Option<String> {
    pending(data_dir)
        .then(|| fs::read_to_string(data_dir.join(FAILURE)).ok())
        .flatten()
}

fn remember_failure(data_dir: &Path, reason: &Error) {
    if let Err(error) = fs::write(data_dir.join(FAILURE), reason.to_string()) {
        tracing::warn!(%error, "could not save why the restore failed");
    }
}

fn forget_failure(data_dir: &Path) {
    if let Err(error) = fs::remove_file(data_dir.join(FAILURE))
        && error.kind() != ErrorKind::NotFound
    {
        tracing::warn!(%error, "could not remove the reason of an earlier failed restore");
    }
}

pub fn previous(data_dir: &Path) -> Result<Vec<PathBuf>> {
    let mut kept = Vec::new();
    for entry in fs::read_dir(data_dir)? {
        let entry = entry?;
        if entry.file_name().to_string_lossy().starts_with(PREVIOUS) {
            kept.push(entry.path());
        }
    }
    kept.sort();
    Ok(kept)
}

pub fn prepare(data_dir: &Path, from: &Path) -> Result<()> {
    if !from.is_absolute() {
        return Err(Error::Invalid("give the full path of the folder".into()));
    }
    if from.extension() == Some(OsStr::new("partial")) {
        return Err(Error::Invalid(format!(
            "{} is a backup that was not finished",
            from.display()
        )));
    }
    if !from.join(DATABASE).is_file() {
        return Err(Error::Invalid(format!(
            "{} holds no {DATABASE}, so it is not a Lumen backup",
            from.display()
        )));
    }
    if lumen_store::in_use(from) {
        return Err(Error::Invalid(format!(
            "{} is open in a running Lumen; choose a backup, or stop that Lumen first",
            from.display()
        )));
    }
    let _lock = lock(data_dir)?;
    let staging = data_dir.join(STAGING);
    remove(&staging)?;
    let prepared = collect(from, &staging)
        .and_then(|()| verify(&staging.join(DATABASE)))
        .and_then(|()| {
            remove(&data_dir.join(STAGED))?;
            fs::rename(&staging, data_dir.join(STAGED))?;
            forget_failure(data_dir);
            Ok(())
        });
    if prepared.is_err() {
        remove(&staging)?;
    }
    prepared
}

pub fn cancel(data_dir: &Path) -> Result<()> {
    let _lock = lock(data_dir)?;
    remove(&data_dir.join(STAGED))?;
    forget_failure(data_dir);
    Ok(())
}

pub fn apply(data_dir: &Path, now: i64) -> Result<Applied> {
    let applied = swap_in(data_dir, now)?;
    match &applied {
        Applied::Failed(error) => remember_failure(data_dir, error),
        Applied::Nothing | Applied::Restored(_) => forget_failure(data_dir),
    }
    Ok(applied)
}

fn swap_in(data_dir: &Path, now: i64) -> Result<Applied> {
    let displaced = data_dir.join(DISPLACED);
    if !pending(data_dir) && !displaced.exists() {
        return Ok(Applied::Nothing);
    }
    let _lock = lock(data_dir)?;
    if !pending(data_dir) {
        keep(data_dir, now)?;
        return Ok(Applied::Nothing);
    }
    if lumen_store::in_use(data_dir) {
        let error = Error::Invalid(
            "another Lumen process is using this data; stop it, then start again to restore".into(),
        );
        return if displaced.exists() {
            Err(error)
        } else {
            Ok(Applied::Failed(error))
        };
    }
    match swap(data_dir) {
        Ok(()) => {
            remove(&data_dir.join(INCOMING))?;
            Ok(Applied::Restored(keep(data_dir, now)?))
        }
        Err(error) => {
            if displaced.exists() && fs::remove_dir(&displaced).is_err() {
                return Err(Error::Storage(format!(
                    "a restore stopped half way; your earlier data is in {}: {error}",
                    displaced.display()
                )));
            }
            Ok(Applied::Failed(error))
        }
    }
}

fn swap(data_dir: &Path) -> Result<()> {
    let staged = data_dir.join(STAGED);
    let incoming = data_dir.join(INCOMING);
    let displaced = data_dir.join(DISPLACED);
    let mut moves = Moves::default();
    let swapped = (|| {
        if staged.is_dir() {
            fs::create_dir_all(&displaced)?;
            moves.data(data_dir, &displaced)?;
            moves.one(staged.clone(), incoming.clone())?;
        }
        moves.data(&incoming, data_dir)
    })();
    if swapped.is_err() {
        moves.undo();
    }
    swapped
}

#[derive(Default)]
struct Moves(Vec<(PathBuf, PathBuf)>);

impl Moves {
    fn data(&mut self, from: &Path, to: &Path) -> Result<()> {
        for name in RESTORED {
            if from.join(name).exists() {
                self.one(from.join(name), to.join(name))?;
            }
        }
        Ok(())
    }

    fn one(&mut self, from: PathBuf, to: PathBuf) -> Result<()> {
        if to.exists() {
            return Err(Error::Storage(format!("{} is in the way", to.display())));
        }
        fs::rename(&from, &to)
            .map_err(|e| Error::Storage(format!("move {}: {e}", from.display())))?;
        self.0.push((from, to));
        Ok(())
    }

    fn undo(self) {
        for (from, to) in self.0.into_iter().rev() {
            if let Err(error) = fs::rename(&to, &from) {
                tracing::error!(%error, path = %to.display(), "could not move back");
            }
        }
    }
}

fn keep(data_dir: &Path, now: i64) -> Result<Option<PathBuf>> {
    let displaced = data_dir.join(DISPLACED);
    if !displaced.exists() || fs::remove_dir(&displaced).is_ok() {
        return Ok(None);
    }
    let name = format!("{PREVIOUS}{}", stamp(now));
    let mut kept = data_dir.join(&name);
    let mut copy = 2;
    while kept.exists() {
        kept = data_dir.join(format!("{name}-{copy}"));
        copy += 1;
    }
    fs::rename(displaced, &kept)?;
    Ok(Some(kept))
}

fn collect(from: &Path, staging: &Path) -> Result<()> {
    fs::create_dir_all(staging)?;
    for name in RESTORED {
        let source = from.join(name);
        if source.is_dir() {
            copy_tree(&source, &staging.join(name), &|file| {
                file.extension() == Some(OsStr::new("lock"))
            })?;
        } else if source.is_file() {
            fs::copy(&source, staging.join(name))
                .map_err(|e| Error::Invalid(format!("copy {}: {e}", source.display())))?;
        }
    }
    Ok(())
}

fn verify(database: &Path) -> Result<()> {
    let store = Store::open(database)?;
    store.ensure_undamaged()?;
    store.close()
}

fn lock(data_dir: &Path) -> Result<File> {
    fs::create_dir_all(data_dir)?;
    let file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(data_dir.join(LOCK))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => {
            Err(Error::Invalid("another restore is being prepared".into()))
        }
        Err(TryLockError::Error(e)) => Err(e.into()),
    }
}

fn remove(dir: &Path) -> Result<()> {
    if dir.exists() {
        fs::remove_dir_all(dir)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_728_000_000_000;

    struct Setup {
        root: tempfile::TempDir,
    }

    impl Setup {
        fn new() -> Self {
            let setup = Self {
                root: tempfile::tempdir().unwrap(),
            };
            seed(&setup.data(), "current");
            seed(&setup.backup(), "saved");
            fs::write(setup.data().join("share.key"), "mine").unwrap();
            fs::write(setup.backup().join("share.key"), "theirs").unwrap();
            setup
        }

        fn data(&self) -> PathBuf {
            self.root.path().join("data")
        }

        fn backup(&self) -> PathBuf {
            self.root.path().join("backup")
        }

        fn current(&self) -> String {
            marker(&self.data())
        }

        fn assert_untouched(&self) {
            assert_eq!(self.current(), "current");
            assert_eq!(
                Store::open(&self.data().join(DATABASE))
                    .unwrap()
                    .collections()
                    .unwrap()
                    .len(),
                0
            );
        }
    }

    fn seed(dir: &Path, text: &str) {
        fs::create_dir_all(dir.join("indexes/one")).unwrap();
        fs::write(dir.join("indexes/one/vectors.f32"), text).unwrap();
        Store::open(&dir.join(DATABASE)).unwrap().close().unwrap();
    }

    fn marker(dir: &Path) -> String {
        fs::read_to_string(dir.join("indexes/one/vectors.f32")).unwrap()
    }

    #[test]
    fn current_data_is_replaced_at_the_next_start_and_kept() {
        let setup = Setup::new();
        prepare(&setup.data(), &setup.backup()).unwrap();
        assert!(pending(&setup.data()));
        assert_eq!(setup.current(), "current");
        let Applied::Restored(Some(kept)) = apply(&setup.data(), NOW).unwrap() else {
            panic!("not restored");
        };
        assert_eq!(setup.current(), "saved");
        assert_eq!(marker(&kept), "current");
        assert!(kept.join(DATABASE).is_file());
        assert_eq!(previous(&setup.data()).unwrap(), [kept]);
        assert_eq!(
            fs::read_to_string(setup.data().join("share.key")).unwrap(),
            "mine"
        );
        assert!(!pending(&setup.data()));
        assert!(matches!(
            apply(&setup.data(), NOW).unwrap(),
            Applied::Nothing
        ));
    }

    #[test]
    fn a_damaged_backup_is_refused_and_nothing_changes() {
        let setup = Setup::new();
        fs::write(setup.backup().join(DATABASE), "not a database".repeat(100)).unwrap();
        prepare(&setup.data(), &setup.backup()).unwrap_err();
        assert!(!pending(&setup.data()));
        assert!(!setup.data().join(STAGING).exists());
        setup.assert_untouched();
    }

    #[test]
    fn a_folder_that_is_not_a_backup_is_refused() {
        let setup = Setup::new();
        let error = prepare(&setup.data(), setup.root.path()).unwrap_err();
        assert!(error.to_string().contains("not a Lumen backup"), "{error}");
        let error = prepare(&setup.data(), Path::new("backup")).unwrap_err();
        assert!(error.to_string().contains("full path"), "{error}");
    }

    #[test]
    fn an_unfinished_backup_is_refused() {
        let setup = Setup::new();
        let unfinished = setup.root.path().join("lumen-2024-10-04.partial");
        seed(&unfinished, "half");
        let error = prepare(&setup.data(), &unfinished).unwrap_err();
        assert!(error.to_string().contains("not finished"), "{error}");
        assert!(!pending(&setup.data()));
    }

    #[test]
    fn a_swap_that_fails_puts_the_current_data_back() {
        let setup = Setup::new();
        prepare(&setup.data(), &setup.backup()).unwrap();
        fs::write(setup.data().join(INCOMING), "in the way").unwrap();
        assert!(matches!(
            apply(&setup.data(), NOW).unwrap(),
            Applied::Failed(_)
        ));
        assert!(!setup.data().join(DISPLACED).exists());
        setup.assert_untouched();
    }

    #[test]
    fn data_another_process_has_open_is_not_swapped() {
        let setup = Setup::new();
        prepare(&setup.data(), &setup.backup()).unwrap();
        let other = Store::open(&setup.data().join(DATABASE)).unwrap();
        let Applied::Failed(error) = apply(&setup.data(), NOW).unwrap() else {
            panic!("swapped under another process");
        };
        assert!(error.to_string().contains("another Lumen process"));
        assert_eq!(setup.current(), "current");
        assert!(pending(&setup.data()));
        drop(other);
        assert!(matches!(
            apply(&setup.data(), NOW).unwrap(),
            Applied::Restored(Some(_))
        ));
        assert_eq!(setup.current(), "saved");
    }

    #[test]
    fn two_restores_in_the_same_second_keep_both_earlier_copies() {
        let setup = Setup::new();
        let mut kept = Vec::new();
        for _ in 0..2 {
            prepare(&setup.data(), &setup.backup()).unwrap();
            let Applied::Restored(Some(path)) = apply(&setup.data(), NOW).unwrap() else {
                panic!("not restored");
            };
            kept.push(path);
        }
        assert_eq!(marker(&kept[0]), "current");
        assert_eq!(marker(&kept[1]), "saved");
        assert_eq!(previous(&setup.data()).unwrap(), kept);
    }

    #[test]
    fn a_folder_open_in_a_running_lumen_is_refused() {
        let setup = Setup::new();
        for open in [setup.backup(), setup.data()] {
            let running = Store::open(&open.join(DATABASE)).unwrap();
            let error = prepare(&setup.data(), &open).unwrap_err();
            assert!(error.to_string().contains("running Lumen"), "{error}");
            assert!(!pending(&setup.data()));
            drop(running);
        }
    }

    #[test]
    fn earlier_data_can_be_restored_while_lumen_runs() {
        let setup = Setup::new();
        prepare(&setup.data(), &setup.backup()).unwrap();
        let Applied::Restored(Some(kept)) = apply(&setup.data(), NOW).unwrap() else {
            panic!("not restored");
        };
        let running = Store::open(&setup.data().join(DATABASE)).unwrap();
        prepare(&setup.data(), &kept).unwrap();
        drop(running);
        apply(&setup.data(), NOW).unwrap();
        assert_eq!(setup.current(), "current");
    }

    #[test]
    fn the_reason_of_a_failed_restore_is_kept_until_it_is_settled() {
        for settle in [
            |setup: &Setup| cancel(&setup.data()).unwrap(),
            |setup: &Setup| prepare(&setup.data(), &setup.backup()).unwrap(),
            |setup: &Setup| {
                fs::remove_file(setup.data().join(INCOMING)).unwrap();
                apply(&setup.data(), NOW).unwrap();
            },
        ] {
            let setup = Setup::new();
            prepare(&setup.data(), &setup.backup()).unwrap();
            assert_eq!(failure(&setup.data()), None);
            fs::write(setup.data().join(INCOMING), "in the way").unwrap();
            apply(&setup.data(), NOW).unwrap();
            let reason = failure(&setup.data()).unwrap();
            assert!(reason.contains("in the way"), "{reason}");
            settle(&setup);
            assert_eq!(failure(&setup.data()), None);
            assert!(!setup.data().join(FAILURE).exists());
        }
    }

    #[test]
    fn a_swap_cut_off_half_way_is_finished_without_losing_either_copy() {
        let setup = Setup::new();
        prepare(&setup.data(), &setup.backup()).unwrap();
        let displaced = setup.data().join(DISPLACED);
        fs::create_dir_all(&displaced).unwrap();
        fs::rename(setup.data().join(DATABASE), displaced.join(DATABASE)).unwrap();
        let Applied::Restored(Some(kept)) = apply(&setup.data(), NOW).unwrap() else {
            panic!("not restored");
        };
        assert_eq!(setup.current(), "saved");
        assert_eq!(marker(&kept), "current");
        assert!(kept.join(DATABASE).is_file());
    }

    #[test]
    fn earlier_data_is_never_written_over() {
        let setup = Setup::new();
        prepare(&setup.data(), &setup.backup()).unwrap();
        let displaced = setup.data().join(DISPLACED);
        fs::create_dir_all(&displaced).unwrap();
        fs::write(displaced.join(DATABASE), "older").unwrap();
        let error = apply(&setup.data(), NOW).unwrap_err();
        assert!(error.to_string().contains("half way"), "{error}");
        assert_eq!(
            fs::read_to_string(displaced.join(DATABASE)).unwrap(),
            "older"
        );
        assert_eq!(setup.current(), "current");
    }

    #[test]
    fn a_waiting_restore_can_be_cancelled() {
        let setup = Setup::new();
        prepare(&setup.data(), &setup.backup()).unwrap();
        cancel(&setup.data()).unwrap();
        assert!(!pending(&setup.data()));
        assert!(matches!(
            apply(&setup.data(), NOW).unwrap(),
            Applied::Nothing
        ));
        setup.assert_untouched();
    }
}
