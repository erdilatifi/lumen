use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

#[derive(Clone)]
pub struct Logs {
    dir: PathBuf,
}

impl Logs {
    pub fn start(dir: &Path) -> io::Result<Self> {
        std::fs::create_dir_all(dir)?;
        let logs = Self {
            dir: dir.to_path_buf(),
        };
        for file in [logs.desktop(), logs.server()] {
            let _ = std::fs::rename(&file, file.with_extension("previous.log"));
        }
        Ok(logs)
    }

    pub fn server(&self) -> PathBuf {
        self.dir.join("server.log")
    }

    fn desktop(&self) -> PathBuf {
        self.dir.join("desktop.log")
    }

    pub fn append(path: &Path) -> io::Result<File> {
        OpenOptions::new().create(true).append(true).open(path)
    }

    pub fn note(&self, line: &str) {
        if let Ok(mut file) = Self::append(&self.desktop()) {
            let _ = file.write_all(format!("{line}\n").as_bytes());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_log_that_cannot_be_set_aside_does_not_stop_the_start() {
        let dir = std::env::temp_dir().join(format!("lumen-logs-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("server.previous.log").join("in-use")).unwrap();
        std::fs::write(dir.join("server.log"), "earlier").unwrap();
        let started = Logs::start(&dir).map(|logs| logs.server());
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(started.unwrap(), dir.join("server.log"));
    }

    #[test]
    fn lines_noted_at_the_same_time_stay_whole() {
        let dir = std::env::temp_dir().join(format!("lumen-lines-{}", std::process::id()));
        let logs = Logs::start(&dir).unwrap();
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| (0..200).for_each(|_| logs.note("one whole line")));
            }
        });
        let written = std::fs::read_to_string(logs.desktop()).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(written.lines().count(), 1600);
        assert!(written.lines().all(|line| line == "one whole line"));
    }
}
