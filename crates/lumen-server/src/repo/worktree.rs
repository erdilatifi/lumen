use std::collections::BTreeSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, PoisonError};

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
    turn: Mutex<()>,
}

struct Place {
    user: PathBuf,
    store: PathBuf,
    path: PathBuf,
    branch: String,
    base: String,
}

impl Worktrees {
    pub fn new(root: &Path) -> Result<Self> {
        let root = std::path::absolute(root)?;
        std::fs::create_dir_all(&root)?;
        Ok(Self {
            root,
            turn: Mutex::new(()),
        })
    }

    pub fn create(&self, repo: &Path, task: &str) -> Result<Worktree> {
        let _turn = self.turn.lock().unwrap_or_else(PoisonError::into_inner);
        let place = self.place(repo, task)?;
        self.prepare_store(&place)?;
        if place.path.exists() || place.tip()?.is_some() {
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
            let _ = place.in_store(&["update-ref", "-d", &place.branch_ref(), &base]);
            return Err(e);
        }
        Ok(Worktree {
            path: place.path,
            branch: place.branch,
            base,
        })
    }

    pub fn remove(&self, repo: &Path, task: &str) -> Result<Cleanup> {
        let _turn = self.turn.lock().unwrap_or_else(PoisonError::into_inner);
        let place = self.place(repo, task)?;
        if !place.path.is_dir() {
            return Err(Error::NotFound(format!("worktree of task '{task}'")));
        }
        let common = git(
            &place.path,
            &["rev-parse", "--path-format=absolute", "--git-common-dir"],
            "",
        )?;
        if std::fs::canonicalize(common)? != std::fs::canonicalize(&place.store)? {
            return Err(Error::Invalid(format!(
                "{} no longer belongs to its repository",
                place.path.display()
            )));
        }
        let tip = place.tip()?;
        let unsaved = place.unsaved(tip.as_deref())?;
        if !unsaved.is_empty() {
            return Ok(Cleanup::Kept(unsaved));
        }
        place.in_store(&["worktree", "remove", &place.path.to_string_lossy()])?;
        if let Some(tip) = tip {
            place.in_store(&["update-ref", "-d", &place.branch_ref(), &tip])?;
        }
        place.in_store(&["update-ref", "-d", &place.base])?;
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
            user,
            store: home.join("repo.git"),
            path: home.join(task),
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

    fn unsaved(&self, tip: Option<&str>) -> Result<Vec<Unsaved>> {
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
        let mut unsaved = vec![
            Unsaved::Changed(named(changed)),
            Unsaved::Ignored(named(ignored)),
            Unsaved::Hidden(hidden),
            Unsaved::Commits(self.unpushed(tip)?),
        ];
        unsaved.retain(|kind| match kind {
            Unsaved::Changed(names)
            | Unsaved::Ignored(names)
            | Unsaved::Hidden(names)
            | Unsaved::Commits(names) => !names.is_empty(),
        });
        Ok(unsaved)
    }

    fn unpushed(&self, tip: Option<&str>) -> Result<Vec<String>> {
        let mut seen = git(&self.path, &["rev-parse", "HEAD"], "")?;
        seen.push('\n');
        seen += &git(&self.path, &["log", "-g", "--format=%H", "HEAD"], "")?;
        if let Some(tip) = tip {
            let branch = self.branch_ref();
            let log = self.in_store(&["log", "-g", "--format=%H", &branch])?;
            seen += &format!("\n{tip}\n{log}");
        }
        let seen: BTreeSet<&str> = seen.split_whitespace().collect();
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
