use std::cell::Cell;
use std::ffi::OsStr;
use std::fs::{self, File, TryLockError};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

const TRIES_WHILE_READ: u32 = 50;
const BETWEEN_TRIES: Duration = Duration::from_millis(100);
const FOLDER: &str = "-before-update";
const STATE: &str = "state.json";
const UNDECIDED: &str = "undecided";
const DATA: &str = "data";
const PROGRAM: &str = "program";
const NEWER_DATA: &str = "newer-data";
const NEWER_PROGRAM: &str = "newer-program";
const IMAGE: &str = "Lumen.AppImage";
const NEXT: &str = ".new-version";
const PROBE: &str = "desktop.probe";
const OWNERS: &str = "owners";
const STAYS: [&str; 13] = [
    "updates",
    "backups",
    "models",
    "crashes",
    "scratch",
    OWNERS,
    PROBE,
    "desktop.lock",
    "desktop-port",
    "desktop.log",
    "desktop.previous.log",
    "server.log",
    "server.previous.log",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Step {
    Prepared,
    Trying,
    Paused,
    Kept,
    Returning,
    Returned,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Appimage,
    Nsis,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct State {
    pub step: Step,
    pub from: String,
    pub to: String,
    pub kind: Kind,
    pub program: PathBuf,
    pub package: PathBuf,
    pub sha256: String,
    #[serde(default)]
    pub asked: bool,
    #[serde(default)]
    pub problem: Option<String>,
    #[serde(default)]
    pub starts_tried: u32,
    #[serde(default)]
    pub saved: u64,
    #[serde(default)]
    pub entries: Vec<String>,
}

impl State {
    pub fn new(from: &str, to: &str, kind: Kind, program: &Path) -> Self {
        Self {
            step: Step::Prepared,
            from: from.to_string(),
            to: to.to_string(),
            kind,
            program: program.to_path_buf(),
            package: PathBuf::new(),
            sha256: String::new(),
            asked: false,
            problem: None,
            starts_tried: 0,
            saved: 0,
            entries: Vec::new(),
        }
    }

    pub fn starts(&self) -> PathBuf {
        match self.kind {
            Kind::Appimage => self.program.clone(),
            Kind::Nsis => self.program.join(window_name()),
        }
    }

    pub fn next(&self) -> PathBuf {
        match self.kind {
            Kind::Appimage => with_ending(&self.program, NEXT),
            Kind::Nsis => self.starts(),
        }
    }

    pub fn next_waits(&self) -> bool {
        self.kind == Kind::Appimage && self.next().exists()
    }
}

pub fn lasting_place(image: PathBuf) -> PathBuf {
    image
        .to_str()
        .and_then(|name| name.strip_suffix(NEXT))
        .map_or_else(|| image.clone(), PathBuf::from)
}

#[derive(Default)]
struct Disk {
    left: Cell<Option<u32>>,
}

impl Disk {
    fn change(&self) -> io::Result<()> {
        match self.left.get() {
            Some(0) => Err(io::Error::other("the power went")),
            Some(left) => {
                self.left.set(Some(left - 1));
                Ok(())
            }
            None => Ok(()),
        }
    }

    fn create_dir(&self, dir: &Path) -> io::Result<()> {
        self.change()?;
        fs::create_dir_all(dir)
    }

    fn create_dir_like(&self, model: &Path, dir: &Path) -> io::Result<()> {
        self.create_dir(dir)?;
        same_rights(model, dir)
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.change()?;
        fs::rename(from, to)?;
        sync_parent(from)?;
        sync_parent(to)
    }

    fn copy(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.change()?;
        fs::copy(from, to)?;
        self.change()?;
        writable(to)?.sync_all()
    }

    fn write(&self, file: &Path, text: &[u8]) -> io::Result<()> {
        self.change()?;
        let mut open = File::create(file)?;
        open.write_all(text)?;
        self.change()?;
        open.sync_all()
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        self.change()?;
        let removed = if path.is_dir() {
            fs::remove_dir_all(path)
        } else {
            fs::remove_file(path)
        };
        match removed {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }
}

pub struct Rollback {
    data: PathBuf,
    folder: PathBuf,
    disk: Disk,
}

impl Rollback {
    pub fn new(data: &Path) -> io::Result<Self> {
        let data = if cfg!(windows) {
            std::path::absolute(data)?
        } else {
            fs::canonicalize(data)?
        };
        let name = data
            .file_name()
            .and_then(OsStr::to_str)
            .ok_or_else(|| io::Error::other("the data folder has no usable name"))?;
        Ok(Self {
            folder: data.with_file_name(format!("{name}{FOLDER}")),
            data,
            disk: Disk::default(),
        })
    }

    pub fn data(&self) -> &Path {
        &self.data
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    pub fn newer_data(&self) -> PathBuf {
        self.folder.join(NEWER_DATA)
    }

    pub fn guard(&self, kind: Kind) -> PathBuf {
        let program = self.folder.join(PROGRAM);
        match kind {
            Kind::Appimage => program.join(IMAGE),
            Kind::Nsis => program.join(guard_name()),
        }
    }

    pub fn state(&self) -> Option<State> {
        let text = fs::read(self.folder.join(STATE)).ok()?;
        let mut state: State = serde_json::from_slice(&text).ok()?;
        if state.step == Step::Trying && !self.folder.join(UNDECIDED).exists() {
            state.step = Step::Kept;
        }
        Some(state)
    }

    pub fn change(&self, change: impl FnOnce(&mut State)) -> io::Result<()> {
        let mut state = self
            .state()
            .ok_or_else(|| io::Error::other("no update is being followed"))?;
        change(&mut state);
        if state.step == Step::Trying {
            self.disk.write(&self.folder.join(UNDECIDED), b"")?;
            sync_folder(&self.folder)?;
        }
        self.write_state(&self.folder, &state)
    }

    pub fn step(&self, step: Step) -> io::Result<()> {
        self.change(|state| state.step = step)
    }

    pub fn keep(&self) -> io::Result<()> {
        self.disk.remove(&self.folder.join(UNDECIDED))?;
        sync_folder(&self.folder)?;
        let _ = self.step(Step::Kept);
        Ok(())
    }

    pub fn place_next(&self, state: &State) -> io::Result<()> {
        if state.next_waits() {
            self.disk.rename(&state.next(), &state.program)?;
        }
        Ok(())
    }

    pub fn save(&self, mut state: State) -> io::Result<()> {
        let (partial, older) = (self.beside(".new"), self.beside(".old"));
        self.disk.remove(&partial)?;
        self.disk.remove(&older)?;
        self.disk.create_dir_like(&self.data, &partial)?;
        self.disk.create_dir(&partial.join(DATA))?;
        self.disk.create_dir(&partial.join(PROGRAM))?;
        self.probe(&partial)?;
        state.entries = self.copied_names()?;
        for name in &state.entries {
            self.copy_tree(&self.data.join(name), &partial.join(DATA).join(name))?;
        }
        let kept = partial.join(PROGRAM);
        match state.kind {
            Kind::Appimage => self.disk.copy(&state.program, &kept.join(IMAGE))?,
            Kind::Nsis => {
                self.copy_tree(&state.program, &kept)?;
                self.disk
                    .copy(&kept.join(window_name()), &kept.join(guard_name()))?;
            }
        }
        state.step = Step::Prepared;
        state.saved = now();
        self.write_state(&partial, &state)?;
        if self.folder.exists() {
            self.disk.rename(&self.folder, &older)?;
        }
        self.disk.rename(&partial, &self.folder)?;
        let _ = self.disk.remove(&older);
        Ok(())
    }

    pub fn go_back(&self) -> io::Result<()> {
        let state = self
            .state()
            .ok_or_else(|| io::Error::other("there is no copy to go back to"))?;
        let copy = self.folder.join(DATA);
        for name in &state.entries {
            if !exists(&copy.join(name)) && !exists(&self.data.join(name)) {
                return Err(io::Error::other(format!("the copy misses {name}")));
            }
        }
        self.program_back(&state)?;
        self.data_back(&state)?;
        self.step(Step::Returned)
    }

    pub fn forget(&self) -> io::Result<()> {
        self.disk.remove(&self.folder.join(STATE))?;
        let _ = self.disk.remove(&self.folder.join(PROGRAM));
        let _ = self.disk.remove(&self.folder.join(NEWER_PROGRAM));
        let _ = self.disk.remove(&self.folder.join(DATA));
        Ok(())
    }

    pub fn tidy(&self) {
        for ending in [".new", ".old"] {
            let _ = self.disk.remove(&self.beside(ending));
        }
        let _ = self.disk.remove(&self.data.join(PROBE));
    }

    pub fn data_in_use(&self) -> bool {
        is_open(&self.data.join("server.log"))
            || fs::read_dir(self.data.join(OWNERS))
                .into_iter()
                .flatten()
                .flatten()
                .any(|owner| is_locked(&owner.path()))
    }

    fn probe(&self, partial: &Path) -> io::Result<()> {
        let (here, there) = (partial.join(PROBE), self.data.join(PROBE));
        self.disk.write(&here, b"")?;
        self.disk.rename(&here, &there)?;
        self.disk.remove(&there)
    }

    fn copied_names(&self) -> io::Result<Vec<String>> {
        let mut names = Vec::new();
        for entry in fs::read_dir(&self.data)? {
            let name = entry?.file_name().into_string().map_err(|name| {
                io::Error::other(format!("{} has an unusable name", name.display()))
            })?;
            if !stays(&name) {
                names.push(name);
            }
        }
        names.sort();
        Ok(names)
    }

    fn copy_tree(&self, from: &Path, to: &Path) -> io::Result<()> {
        let kind = fs::metadata(from)?;
        if kind.is_dir() {
            self.disk.create_dir_like(from, to)?;
            for entry in fs::read_dir(from)? {
                let name = entry?.file_name();
                self.copy_tree(&from.join(&name), &to.join(&name))?;
            }
            sync_folder(to)
        } else if kind.is_file() {
            self.disk.copy(from, to)
        } else {
            Ok(())
        }
    }

    fn program_back(&self, state: &State) -> io::Result<()> {
        let kept = self.folder.join(PROGRAM);
        match state.kind {
            Kind::Appimage => {
                self.file_back(&kept.join(IMAGE), &state.program)?;
                self.disk.remove(&state.next())
            }
            Kind::Nsis => {
                self.disk.create_dir(&state.program)?;
                self.folder_back(&kept, &state.program, &self.folder.join(NEWER_PROGRAM))
            }
        }
    }

    fn folder_back(&self, kept: &Path, target: &Path, newer: &Path) -> io::Result<()> {
        for entry in fs::read_dir(target)? {
            let name = entry?.file_name();
            if !kept.join(&name).exists() {
                self.disk.create_dir(newer)?;
                self.move_aside(&target.join(&name), &newer.join(&name))?;
            }
        }
        for entry in fs::read_dir(kept)? {
            let name = entry?.file_name();
            if name == OsStr::new(&guard_name()) {
                continue;
            }
            let (from, to) = (kept.join(&name), target.join(&name));
            if from.is_dir() {
                self.disk.create_dir(&to)?;
                self.folder_back(&from, &to, &newer.join(&name))?;
            } else {
                self.file_back(&from, &to)?;
            }
        }
        Ok(())
    }

    fn file_back(&self, kept: &Path, target: &Path) -> io::Result<()> {
        if same(kept, target).unwrap_or(false) {
            return Ok(());
        }
        let staged = with_ending(target, ".old-version");
        self.disk.copy(kept, &staged)?;
        self.disk.rename(&staged, target)
    }

    fn data_back(&self, state: &State) -> io::Result<()> {
        let (copy, newer) = (self.folder.join(DATA), self.newer_data());
        self.disk.create_dir(&newer)?;
        for entry in fs::read_dir(&self.data)? {
            let name = entry?.file_name();
            let is_back = state
                .entries
                .iter()
                .any(|entry| name == OsStr::new(entry) && !exists(&copy.join(entry)));
            if !is_back && !name.to_str().is_some_and(stays) {
                self.move_aside(&self.data.join(&name), &newer.join(&name))?;
            }
        }
        for name in &state.entries {
            if exists(&copy.join(name)) {
                self.disk.rename(&copy.join(name), &self.data.join(name))?;
            }
        }
        Ok(())
    }

    fn move_aside(&self, from: &Path, to: &Path) -> io::Result<()> {
        let mut free = to.to_path_buf();
        let mut number = 2;
        while exists(&free) {
            free = with_ending(to, &format!(".{number}"));
            number += 1;
        }
        self.disk.rename(from, &free)
    }

    fn write_state(&self, folder: &Path, state: &State) -> io::Result<()> {
        let (file, new) = (folder.join(STATE), folder.join("state.json.new"));
        let text = serde_json::to_vec_pretty(state)?;
        while_read_by_others(|| {
            self.disk.write(&new, &text)?;
            self.disk.rename(&new, &file)
        })
    }

    fn beside(&self, ending: &str) -> PathBuf {
        with_ending(&self.folder, ending)
    }
}

pub fn window_name() -> String {
    format!("lumen-desktop{}", std::env::consts::EXE_SUFFIX)
}

fn guard_name() -> String {
    format!("lumen-guard{}", std::env::consts::EXE_SUFFIX)
}

fn stays(name: &str) -> bool {
    STAYS.contains(&name)
}

fn exists(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

fn with_ending(path: &Path, ending: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(ending);
    name.into()
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs())
}

fn while_read_by_others(act: impl Fn() -> io::Result<()>) -> io::Result<()> {
    let mut done = act();
    for _ in 1..TRIES_WHILE_READ {
        if !done.as_ref().is_err_and(is_read_by_others) {
            break;
        }
        std::thread::sleep(BETWEEN_TRIES);
        done = act();
    }
    done
}

#[cfg(windows)]
fn is_read_by_others(error: &io::Error) -> bool {
    const ACCESS_DENIED: i32 = 5;
    const SHARING_VIOLATION: i32 = 32;

    matches!(
        error.raw_os_error(),
        Some(ACCESS_DENIED | SHARING_VIOLATION)
    )
}

#[cfg(not(windows))]
fn is_read_by_others(_: &io::Error) -> bool {
    false
}

pub fn is_locked(path: &Path) -> bool {
    File::open(path)
        .is_ok_and(|file| matches!(file.try_lock_shared(), Err(TryLockError::WouldBlock)))
}

#[cfg(unix)]
fn is_open(log: &Path) -> bool {
    is_locked(log)
}

#[cfg(windows)]
fn is_open(log: &Path) -> bool {
    use std::os::windows::fs::OpenOptionsExt;

    log.exists()
        && File::options()
            .append(true)
            .share_mode(0)
            .open(log)
            .is_err()
}

fn same(one: &Path, other: &Path) -> io::Result<bool> {
    let (mut one, mut other) = (File::open(one)?, File::open(other)?);
    let mut left = one.metadata()?.len();
    if left != other.metadata()?.len() {
        return Ok(false);
    }
    let (mut here, mut there) = (vec![0; 1 << 16], vec![0; 1 << 16]);
    while left > 0 {
        let size = left.min(1 << 16) as usize;
        one.read_exact(&mut here[..size])?;
        other.read_exact(&mut there[..size])?;
        if here[..size] != there[..size] {
            return Ok(false);
        }
        left -= size as u64;
    }
    Ok(true)
}

#[cfg(unix)]
fn same_rights(model: &Path, folder: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;

    let mode = fs::metadata(model)?.permissions().mode();
    fs::set_permissions(folder, fs::Permissions::from_mode(mode | 0o700))
}

#[cfg(not(unix))]
fn same_rights(_: &Path, _: &Path) -> io::Result<()> {
    Ok(())
}

#[cfg(unix)]
fn writable(file: &Path) -> io::Result<File> {
    File::open(file)
}

#[cfg(not(unix))]
fn writable(file: &Path) -> io::Result<File> {
    let mut rights = fs::metadata(file)?.permissions();
    if rights.readonly() {
        #[allow(clippy::permissions_set_readonly_false)]
        rights.set_readonly(false);
        fs::set_permissions(file, rights)?;
    }
    File::options().write(true).open(file)
}

fn sync_parent(path: &Path) -> io::Result<()> {
    path.parent().map_or(Ok(()), sync_folder)
}

#[cfg(unix)]
fn sync_folder(folder: &Path) -> io::Result<()> {
    File::open(folder)?.sync_all()
}

#[cfg(not(unix))]
fn sync_folder(_: &Path) -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
#[path = "rollback_tests.rs"]
mod tests;
