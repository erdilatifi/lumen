use std::fs::{self, File, TryLockError};
use std::io;
use std::path::{Path, PathBuf};

const UNPUBLISHED: &str = "new";

pub struct Alive {
    path: PathBuf,
    _lock: File,
}

impl Alive {
    pub(crate) fn hold(dir: &Path, id: &str) -> io::Result<Self> {
        fs::create_dir_all(dir)?;
        let unpublished = dir.join(id).with_extension(UNPUBLISHED);
        let lock = File::create(&unpublished)?;
        lock.try_lock()?;
        let path = dir.join(id);
        fs::rename(unpublished, &path)?;
        Ok(Self { path, _lock: lock })
    }
}

impl Drop for Alive {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

pub(crate) fn held(dir: &Path, id: &str) -> bool {
    File::open(dir.join(id))
        .is_ok_and(|file| matches!(file.try_lock(), Err(TryLockError::WouldBlock)))
}

pub(crate) fn sweep(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for path in entries.flatten().map(|entry| entry.path()) {
        if path.extension().is_none() && File::open(&path).is_ok_and(|file| file.try_lock().is_ok())
        {
            let _ = fs::remove_file(&path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Alive, held, sweep};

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
