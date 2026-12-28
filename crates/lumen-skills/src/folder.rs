use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use blake3::{Hash, Hasher};
use lumen_core::injection::invisible;

use crate::Refusal;

const FILES: usize = 500;
const DEPTH: usize = 6;
const FOLDER_BYTES: u64 = 20 * 1024 * 1024;
const TEXT_BYTES: u64 = 256 * 1024;
const VERSION_CONTROL: &str = ".git";

pub type Files = BTreeMap<String, Hash>;

pub fn list(root: &Path) -> Result<Files, Refusal> {
    let mut files = Files::new();
    let mut left = FOLDER_BYTES;
    let mut folders = vec![(root.to_owned(), String::new(), 1)];
    while let Some((folder, prefix, depth)) = folders.pop() {
        for entry in fs::read_dir(&folder).map_err(|e| unreadable(&prefix, &e))? {
            let entry = entry.map_err(|e| unreadable(&prefix, &e))?;
            let name = entry.file_name();
            if name == VERSION_CONTROL {
                continue;
            }
            let path = format!("{prefix}{}", plain(&name)?);
            let kind = entry.file_type().map_err(|e| unreadable(&path, &e))?;
            if kind.is_symlink() {
                return Err(Refusal::new(format!("{path:?} is a link")));
            }
            if kind.is_dir() {
                if depth == DEPTH {
                    return Err(Refusal::new("its folders are nested too deeply"));
                }
                folders.push((entry.path(), format!("{path}/"), depth + 1));
                continue;
            }
            if !kind.is_file() {
                return Err(Refusal::new(format!("{path:?} is not a plain file")));
            }
            if files.len() == FILES {
                return Err(Refusal::new(format!("it has more than {FILES} files")));
            }
            let (hash, size) = hash(&entry.path(), left).map_err(|e| unreadable(&path, &e))?;
            left = left
                .checked_sub(size)
                .ok_or_else(|| Refusal::new("its files are too large"))?;
            files.insert(path, hash);
        }
    }
    Ok(files)
}

pub fn digest(files: &Files) -> String {
    let mut whole = Hasher::new();
    for (path, hash) in files {
        whole.update(&(path.len() as u64).to_le_bytes());
        whole.update(path.as_bytes());
        whole.update(hash.as_bytes());
    }
    whole.finalize().to_hex().to_string()
}

pub fn text(root: &Path, files: &Files, path: &str) -> Result<String, Refusal> {
    let expected = files
        .get(path)
        .ok_or_else(|| Refusal::new(format!("the skill has no file {path:?}")))?;
    let mut bytes = Vec::new();
    let place: PathBuf = root.join(path);
    File::open(place)
        .and_then(|file| file.take(TEXT_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|e| unreadable(path, &e))?;
    if bytes.len() as u64 > TEXT_BYTES {
        return Err(Refusal::new(format!("{path:?} is too large to read")));
    }
    if blake3::hash(&bytes) != *expected {
        return Err(Refusal::new(format!("{path:?} has changed")));
    }
    let text =
        String::from_utf8(bytes).map_err(|_| Refusal::new(format!("{path:?} is not text")))?;
    let text = text
        .strip_prefix('\u{FEFF}')
        .map(str::to_owned)
        .unwrap_or(text);
    if text.chars().any(hides) {
        return Err(Refusal::new(format!("{path:?} has hidden characters")));
    }
    Ok(text)
}

pub fn hides(c: char) -> bool {
    invisible(c) || (c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
}

fn plain(name: &std::ffi::OsStr) -> Result<&str, Refusal> {
    name.to_str()
        .filter(|name| {
            !name
                .chars()
                .any(|c| invisible(c) || c.is_control() || c == '\\')
        })
        .ok_or_else(|| Refusal::new(format!("{name:?} is not a plain file name")))
}

fn hash(path: &Path, limit: u64) -> io::Result<(Hash, u64)> {
    let mut hasher = Hasher::new();
    hasher.update_reader(File::open(path)?.take(limit + 1))?;
    Ok((hasher.finalize(), hasher.count()))
}

fn unreadable(path: &str, error: &io::Error) -> Refusal {
    Refusal::new(format!("{path:?} cannot be read: {error}"))
}
