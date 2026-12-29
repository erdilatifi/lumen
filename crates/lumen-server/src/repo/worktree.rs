use std::collections::BTreeSet;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use lumen_core::{Error, Result};
use lumen_process::environment;
use sha2::{Digest, Sha256};

const SETTINGS: &[&str] = &[
    "core.hooksPath=/dev/null",
    "core.fsmonitor=false",
    "core.untrackedCache=false",
    "core.trustctime=true",
    "core.checkStat=default",
    "core.longpaths=true",
    "protocol.file.allow=always",
];

const FILE_SETTINGS: &[&str] = &["core.autocrlf", "core.eol", "core.symlinks"];

const MAKING: &str = "making";
const REMOVING: &str = "removing";
const LEFT_OVER_AFTER: Duration = Duration::from_secs(600);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Worktree {
    pub path: PathBuf,
    pub branch: String,
    pub base: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unsaved {
    Changed(Vec<String>),
    Ignored(Vec<String>),
    Hidden(Vec<String>),
    Commits(Vec<String>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cleanup {
    Removed,
    Kept(Vec<Unsaved>),
}

pub struct Worktrees {
    root: PathBuf,
}

struct Place {
    task: String,
    user: PathBuf,
    home: PathBuf,
    store: PathBuf,
    path: PathBuf,
    branch: String,
    base: String,
}

impl Worktrees {
    pub fn new(root: &Path) -> Result<Self> {
        let root = std::path::absolute(root)?;
        std::fs::create_dir_all(&root)?;
        Ok(Self { root })
    }

    pub fn create(&self, repo: &Path, task: &str) -> Result<Worktree> {
        let place = self.place(repo, task)?;
        let _turn = place.turn()?;
        self.prepare_store(&place)?;
        if place.marked(MAKING) {
            place.discard()?;
        }
        if place.occupied() || place.tip()?.is_some() {
            return Err(Error::Invalid(format!("task '{task}' has a worktree")));
        }
        let user = place.user.to_string_lossy();
        let head = format!("+HEAD:{}", place.base);
        place.in_store(&[
            "fetch",
            "--quiet",
            "--no-tags",
            "--no-write-fetch-head",
            "--no-auto-maintenance",
            "--no-recurse-submodules",
            "--update-shallow",
            &user,
            &head,
        ])?;
        let base = place.in_store(&["rev-parse", "--verify", &place.base])?;
        place.mark(MAKING)?;
        let path = place.path.to_string_lossy();
        let added = place.in_store(&[
            "worktree",
            "add",
            "--quiet",
            "--no-track",
            "-b",
            &place.branch,
            &path,
            &base,
        ]);
        if let Err(e) = added {
            place.discard()?;
            return Err(e);
        }
        place.unmark(MAKING)?;
        Ok(Worktree {
            path: place.path,
            branch: place.branch,
            base,
        })
    }

    pub fn remove(&self, repo: &Path, task: &str) -> Result<Cleanup> {
        let place = self.place(repo, task)?;
        let _turn = place.turn()?;
        if place.marked(MAKING) {
            place.discard()?;
            return Ok(Cleanup::Removed);
        }
        let there = place.occupied();
        let known = place.store.is_dir();
        let tip = if known { place.tip()? } else { None };
        if !known || (!there && tip.is_none() && !place.marked(REMOVING)) {
            return Err(Error::NotFound(format!("worktree of task '{task}'")));
        }
        if there {
            place.check_own()?;
        }
        let unsaved = place.unsaved(there, tip.as_deref())?;
        if !unsaved.is_empty() {
            return Ok(Cleanup::Kept(unsaved));
        }
        if there {
            place.set_aside()?;
        }
        place.clear(tip.as_deref())?;
        Ok(Cleanup::Removed)
    }

    fn place(&self, repo: &Path, task: &str) -> Result<Place> {
        let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        if task.is_empty() || task.len() > 64 || task.starts_with('-') || !task.chars().all(plain) {
            return Err(Error::Invalid(format!(
                "task name '{task}' must be 1 to 64 of a-z, 0-9 and '-', and not start with '-'"
            )));
        }
        let user = PathBuf::from(git(repo, &["rev-parse", "--show-toplevel"], "")?);
        let common = std::fs::canonicalize(git(
            &user,
            &["rev-parse", "--path-format=absolute", "--git-common-dir"],
            "",
        )?)?;
        let root = std::fs::canonicalize(&self.root)?;
        if root.starts_with(std::fs::canonicalize(&user)?) || root.starts_with(&common) {
            return Err(Error::Invalid(format!(
                "{} is inside the repository",
                self.root.display()
            )));
        }
        let key = hex::encode(Sha256::digest(common.as_os_str().as_encoded_bytes()));
        let home = self.root.join(&key[..16]);
        Ok(Place {
            task: task.to_string(),
            user,
            store: home.join("repo.git"),
            path: home.join(task),
            home,
            branch: format!("lumen/{task}"),
            base: format!("refs/lumen/base/{task}"),
        })
    }

    fn prepare_store(&self, place: &Place) -> Result<()> {
        std::fs::create_dir_all(&place.store)?;
        let format = git(&place.user, &["rev-parse", "--show-object-format"], "")?;
        place.in_store(&[
            "init",
            "--quiet",
            "--bare",
            "--template=",
            &format!("--object-format={format}"),
        ])?;
        place.in_store(&["config", "core.logAllRefUpdates", "true"])?;
        place.in_store(&["config", "core.longpaths", "true"])?;
        place.in_store(&["config", "gc.worktreePruneExpire", "never"])?;
        for name in FILE_SETTINGS {
            let value = git(&place.user, &["config", "--default", "", "--get", name], "")?;
            if value.is_empty() {
                place.in_store(&["config", "--local", name, ""])?;
                place.in_store(&["config", "--local", "--unset-all", name])?;
            } else {
                place.in_store(&["config", "--local", name, &value])?;
            }
        }
        Ok(())
    }
}

impl Place {
    fn in_store(&self, args: &[&str]) -> Result<String> {
        self.in_store_with(args, "")
    }

    fn in_store_with(&self, args: &[&str], input: &str) -> Result<String> {
        let store = format!("--git-dir={}", self.store.display());
        let args: Vec<&str> = std::iter::once(store.as_str())
            .chain(args.iter().copied())
            .collect();
        git(&self.store, &args, input)
    }

    fn branch_ref(&self) -> String {
        format!("refs/heads/{}", self.branch)
    }

    fn tip(&self) -> Result<Option<String>> {
        let tip = self.in_store(&["for-each-ref", "--format=%(objectname)", &self.branch_ref()])?;
        Ok(Some(tip).filter(|tip| !tip.is_empty()))
    }

    fn turn(&self) -> Result<File> {
        std::fs::create_dir_all(&self.home)?;
        let file = File::create(self.home.join("lock"))?;
        file.lock()?;
        self.drop_stale_locks()?;
        Ok(file)
    }

    fn drop_stale_locks(&self) -> Result<()> {
        for name in [
            "config.lock".to_string(),
            "packed-refs.lock".to_string(),
            format!("{}.lock", self.branch_ref()),
            format!("{}.lock", self.base),
        ] {
            drop_left_over(&self.store.join(name))?;
        }
        Ok(())
    }

    fn marker(&self, name: &str) -> PathBuf {
        self.home.join(format!("{}.{name}", self.task))
    }

    fn marked(&self, name: &str) -> bool {
        self.marker(name).is_file()
    }

    fn mark(&self, name: &str) -> Result<()> {
        Ok(std::fs::write(self.marker(name), "")?)
    }

    fn unmark(&self, name: &str) -> Result<()> {
        remove_if_there(std::fs::remove_file(self.marker(name)))
    }

    fn occupied(&self) -> bool {
        self.path.symlink_metadata().is_ok()
    }

    fn check_own(&self) -> Result<()> {
        let elsewhere = || {
            Error::Invalid(format!(
                "{} no longer belongs to its repository",
                self.path.display()
            ))
        };
        if self.path.symlink_metadata()?.file_type().is_symlink() {
            return Err(elsewhere());
        }
        let common = git(
            &self.path,
            &["rev-parse", "--path-format=absolute", "--git-common-dir"],
            "",
        )?;
        if std::fs::canonicalize(common)? != std::fs::canonicalize(&self.store)? {
            return Err(elsewhere());
        }
        Ok(())
    }

    fn set_aside(&self) -> Result<()> {
        self.mark(REMOVING)?;
        std::fs::rename(&self.path, self.marker("aside")).map_err(|e| {
            Error::Conflict(format!(
                "{} is in use, close what has it open and try again: {e}",
                self.path.display()
            ))
        })
    }

    fn discard(&self) -> Result<()> {
        if self.occupied() {
            self.set_aside()?;
        }
        let tip = self.tip()?;
        self.clear(tip.as_deref())
    }

    fn clear(&self, tip: Option<&str>) -> Result<()> {
        if self.marked(REMOVING) {
            remove_if_there(std::fs::remove_dir_all(self.marker("aside")))?;
        }
        remove_if_there(std::fs::remove_dir_all(
            self.store.join("worktrees").join(&self.task),
        ))?;
        if let Some(tip) = tip {
            self.in_store(&["update-ref", "-d", &self.branch_ref(), tip])?;
        }
        self.in_store(&["update-ref", "-d", &self.base])?;
        self.unmark(MAKING)?;
        self.unmark(REMOVING)
    }

    fn unsaved(&self, there: bool, tip: Option<&str>) -> Result<Vec<Unsaved>> {
        let mut unsaved = if there {
            self.unsaved_files()?
        } else {
            Vec::new()
        };
        unsaved.push(Unsaved::Commits(self.unpushed(tip)?));
        unsaved.retain(|kind| match kind {
            Unsaved::Changed(names)
            | Unsaved::Ignored(names)
            | Unsaved::Hidden(names)
            | Unsaved::Commits(names) => !names.is_empty(),
        });
        Ok(unsaved)
    }

    fn unsaved_files(&self) -> Result<Vec<Unsaved>> {
        let status = git(
            &self.path,
            &[
                "status",
                "--porcelain=v1",
                "-z",
                "--no-renames",
                "--untracked-files=all",
                "--ignored=traditional",
                "--ignore-submodules=none",
            ],
            "",
        )?;
        let (ignored, changed): (Vec<_>, Vec<_>) = status
            .split_terminator('\0')
            .partition(|entry| entry.starts_with("!! "));
        let named = |entries: Vec<&str>| entries.iter().map(|e| e[3..].to_string()).collect();
        let hidden = git(&self.path, &["ls-files", "-v", "-z"], "")?
            .split_terminator('\0')
            .filter(|entry| entry.starts_with(|flag: char| flag == 'S' || flag.is_lowercase()))
            .map(|entry| entry[2..].to_string())
            .collect();
        Ok(vec![
            Unsaved::Changed(named(changed)),
            Unsaved::Ignored(named(ignored)),
            Unsaved::Hidden(hidden),
        ])
    }

    fn unpushed(&self, tip: Option<&str>) -> Result<Vec<String>> {
        let mut seen = String::new();
        if self
            .store
            .join("worktrees")
            .join(&self.task)
            .join("HEAD")
            .is_file()
        {
            let head = format!("worktrees/{}/HEAD", self.task);
            seen += &self.in_store(&["rev-parse", "--verify", &head])?;
            seen.push('\n');
            seen += &self.in_store(&["log", "-g", "--format=%H", &head])?;
        }
        if let Some(tip) = tip {
            let branch = self.branch_ref();
            let log = self.in_store(&["log", "-g", "--format=%H", &branch])?;
            seen += &format!("\n{tip}\n{log}");
        }
        let seen: BTreeSet<&str> = seen.split_whitespace().collect();
        if seen.is_empty() {
            return Ok(Vec::new());
        }
        let mut wanted: Vec<&str> = seen.iter().copied().collect();
        let base = format!("^{}", self.base);
        wanted.push(&base);
        let new = self.in_store_with(&["rev-list", "--stdin"], &(wanted.join("\n") + "\n"))?;
        Ok(new
            .lines()
            .filter(|commit| seen.contains(commit) && !self.user_has(commit))
            .map(str::to_string)
            .collect())
    }

    fn user_has(&self, commit: &str) -> bool {
        git(
            &self.user,
            &["for-each-ref", "--count=1", "--contains", commit],
            "",
        )
        .is_ok_and(|found| !found.is_empty())
    }
}

fn drop_left_over(lock: &Path) -> Result<()> {
    let changed = match lock.metadata() {
        Ok(found) => found.modified()?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    if changed.elapsed().is_ok_and(|age| age >= LEFT_OVER_AFTER) {
        return remove_if_there(std::fs::remove_file(lock));
    }
    Err(Error::Conflict(format!(
        "{} is in use, try again",
        lock.display()
    )))
}

fn remove_if_there(removed: std::io::Result<()>) -> Result<()> {
    match removed {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

pub(super) fn git(dir: &Path, args: &[&str], input: &str) -> Result<String> {
    let mut child = Command::new("git")
        .current_dir(dir)
        .env_clear()
        .envs(environment::for_git())
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_NO_LAZY_FETCH", "1")
        .args(SETTINGS.iter().flat_map(|setting| ["-c", setting]))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut stdin = child.stdin.take();
    let input = input.to_string();
    let writer = std::thread::spawn(move || stdin.as_mut().map(|s| s.write_all(input.as_bytes())));
    let out = child.wait_with_output()?;
    let _ = writer.join();
    if out.status.success() {
        let text = String::from_utf8_lossy(&out.stdout);
        return Ok(text.trim_end_matches(['\n', '\r']).to_string());
    }
    let said = String::from_utf8_lossy(&out.stderr);
    let reason: Vec<&str> = said.split_whitespace().collect();
    Err(Error::Upstream(format!("git failed: {}", reason.join(" "))))
}
