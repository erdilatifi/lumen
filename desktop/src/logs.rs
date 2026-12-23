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
            if file.exists() {
                std::fs::rename(&file, file.with_extension("previous.log"))?;
            }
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
            let _ = writeln!(file, "{line}");
        }
    }
}
