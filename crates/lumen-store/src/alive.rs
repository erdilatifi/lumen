use std::fs::{self, File, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

const UNPUBLISHED: &str = "new";
const ABANDONED_AFTER: Duration = Duration::from_secs(60);

pub struct Alive {
    path: PathBuf,
    _lock: File,
}

impl Alive {
    pub(crate) fn hold(dir: &Path, id: &str) -> io::Result<Self> {
        fs::create_dir_all(dir)?;
        let unpublished = dir.join(id).with_extension(UNPUBLISHED);
        let path = dir.join(id);
        let lock = publish(&unpublished, &path).inspect_err(|_| {
            let _ = fs::remove_file(&unpublished);
        })?;
        Ok(Self { path, _lock: lock })
    }
}

fn publish(unpublished: &Path, path: &Path) -> io::Result<File> {
    let lock = File::create(unpublished)?;
    lock.try_lock()?;
    fs::rename(unpublished, path)?;
    Ok(lock)
}

impl Drop for Alive {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

pub(crate) fn held(dir: &Path, id: &str) -> bool {
    File::open(dir.join(id))
        .is_ok_and(|file| matches!(file.try_lock_shared(), Err(TryLockError::WouldBlock)))
}

pub fn in_use(data_dir: &Path) -> bool {
    let owners = data_dir.join(crate::meta::OWNERS_DIR);
    fs::read_dir(&owners)
        .into_iter()
        .flatten()
        .flatten()
        .any(|entry| {
            entry
                .file_name()
                .to_str()
                .is_some_and(|id| held(&owners, id))
        })
}

fn unlocked(path: &Path) -> bool {
    File::open(path).is_ok_and(|file| file.try_lock_shared().is_ok())
}

fn abandoned(path: &Path) -> bool {
    fs::metadata(path)
        .and_then(|file| file.modified())
        .ok()
        .and_then(|at| at.elapsed().ok())
        .is_some_and(|age| age > ABANDONED_AFTER)
}

pub(crate) fn sweep(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for path in entries.flatten().map(|entry| entry.path()) {
        if (path.extension().is_none() || abandoned(&path)) && unlocked(&path) {
            let _ = fs::remove_file(&path);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::time::{Duration, SystemTime};

    use super::{Alive, held, sweep};

    #[test]
    fn one_look_at_a_dead_file_does_not_make_it_look_alive_to_another() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("dead"), "").unwrap();
        let other_look = File::open(dir.path().join("dead")).unwrap();
        other_look.try_lock_shared().unwrap();
        assert!(!held(dir.path(), "dead"));
    }

    #[test]
    fn a_file_that_cannot_be_published_is_not_left_behind() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("a/taken")).unwrap();
        assert!(Alive::hold(dir.path(), "a").is_err());
        assert!(!dir.path().join("a.new").exists());
    }

    #[test]
    fn an_unpublished_file_is_swept_only_once_it_is_old() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("fresh.new"), "").unwrap();
        let old = File::create(dir.path().join("old.new")).unwrap();
        old.set_modified(SystemTime::now() - Duration::from_secs(3600))
            .unwrap();
        drop(old);
        sweep(dir.path());
        assert!(dir.path().join("fresh.new").exists());
        assert!(!dir.path().join("old.new").exists());
    }

    #[test]
    fn a_holder_is_seen_until_it_lets_go_and_dead_files_are_swept() {
        let dir = tempfile::tempdir().unwrap();
        let alive = Alive::hold(dir.path(), "a").unwrap();
        std::fs::write(dir.path().join("dead"), "").unwrap();
        sweep(dir.path());
        assert!(held(dir.path(), "a"));
        assert!(!held(dir.path(), "dead"));
        assert!(!dir.path().join("dead").exists());
        drop(alive);
        assert!(!held(dir.path(), "a"));
        assert!(!dir.path().join("a").exists());
    }
}
