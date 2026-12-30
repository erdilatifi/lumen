use std::collections::BTreeSet;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use lumen_core::{Error, Result};
use lumen_process::environment;
use sha2::{Digest, Sha256};

use super::content;

pub(super) const SETTINGS: &[&str] = &[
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
const STORE: &str = "repo.git";
const EMPTIED: &str = "repo.gone";
const BASES: &str = "refs/lumen/base/";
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Held {
    pub task: String,
    pub branch: String,
    pub bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Author {
    pub name: String,
    pub email: String,
}

impl Author {
    pub fn of(repo: &Path) -> Result<Self> {
        let known = |name| {
            git(repo, &["config", "--default", "", "--get", name], "")
                .map(|value| value.trim().to_owned())
                .and_then(|value| match value.is_empty() {
                    true => Err(Error::Invalid(format!(
                        "git does not know who you are: set {name} in this repository first"
                    ))),
                    false => Ok(value),
                })
        };
        Ok(Self {
            name: known("user.name")?,
            email: known("user.email")?,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit {
    pub id: String,
    pub title: String,
}

pub fn commits(dir: &Path, base: &str) -> Result<Vec<Commit>> {
    let said = git(
        dir,
        &["log", "--format=%H %s", &format!("{base}..HEAD"), "--"],
        "",
    )?;
    Ok(said
        .lines()
        .filter_map(|line| line.split_once(' '))
        .map(|(id, title)| Commit {
            id: id.to_owned(),
            title: title.to_owned(),
        })
        .collect())
}

pub fn is_tracked(dir: &Path, path: &str) -> Result<bool> {
    let only = format!(":(top,literal){path}");
    Ok(!git(dir, &["ls-files", "-z", "--", &only], "")?.is_empty())
}

pub struct Worktrees {
    root: PathBuf,
}

struct Place {
    task: String,
    home: PathBuf,
    store: PathBuf,
    path: PathBuf,
    branch: String,
    base: String,
}

impl Worktrees {
    pub fn new(root: &Path) -> Result<Self> {
        Ok(Self {
            root: std::path::absolute(root)?,
        })
    }

    pub fn create(&self, repo: &Path, task: &str) -> Result<Worktree> {
        named(task)?;
        let user = PathBuf::from(git(repo, &["rev-parse", "--show-toplevel"], "")?);
        let place = Place::new(self.home_of(&user)?, task);
        let _turn = place.turn()?;
        place.prepare_store(&user)?;
        if place.marked(MAKING) {
            place.discard()?;
        }
        if place.occupied() || place.tip()?.is_some() {
            return Err(Error::Invalid(format!("task '{task}' has a worktree")));
        }
        let user = user.to_string_lossy();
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

    pub fn remove(&self, repo: Option<&Path>, task: &str) -> Result<Cleanup> {
        let place = self.find(task)?;
        let _turn = place.turn()?;
        if place.marked(MAKING) {
            place.discard()?;
            place.drop_empty_store()?;
            return Ok(Cleanup::Removed);
        }
        let there = place.occupied();
        if !place.store.is_dir() {
            return Err(Error::NotFound(format!("worktree of task '{task}'")));
        }
        let tip = place.tip()?;
        if there {
            place.check_own()?;
        }
        let unsaved = place.unsaved(repo, there, tip.as_deref())?;
        if !unsaved.is_empty() {
            return Ok(Cleanup::Kept(unsaved));
        }
        if there {
            place.set_aside()?;
        }
        place.clear(tip.as_deref())?;
        place.drop_empty_store()?;
        Ok(Cleanup::Removed)
    }

    pub fn open(&self, task: &str) -> Result<PathBuf> {
        let place = self.find(task)?;
        if !place.occupied() || place.marked(MAKING) || place.marked(REMOVING) {
            return Err(Error::NotFound(format!("worktree of task '{task}'")));
        }
        place.check_own()?;
        Ok(place.path)
    }

    pub fn commit(
        &self,
        task: &str,
        author: &Author,
        message: &str,
        is_as_shown: impl Fn(&Path) -> Result<bool>,
    ) -> Result<String> {
        let place = self.find(task)?;
        let _turn = place.turn()?;
        let path = self.open(task)?;
        let as_shown = || match is_as_shown(&path)? {
            true => Ok(()),
            false => Err(Error::Conflict(
                "the files changed since they were shown, look at them again".into(),
            )),
        };
        as_shown()?;
        let on = git(&path, &["rev-parse", "--symbolic-full-name", "HEAD"], "")?;
        if on != place.branch_ref() {
            return Err(Error::Conflict(format!(
                "the working copy is no longer on its branch {}",
                place.branch
            )));
        }
        let names = content::changed(&path, "HEAD")?;
        if let Some(inner) = names.iter().find(|name| name.ends_with('/')) {
            return Err(Error::Invalid(format!(
                "'{inner}' is a repository of its own and cannot be committed"
            )));
        }
        git(&path, &["read-tree", "HEAD"], "")?;
        let staged: String = names.iter().map(|name| format!("{name}\0")).collect();
        git(
            &path,
            &[
                "update-index",
                "--add",
                "--remove",
                "--replace",
                "-z",
                "--stdin",
            ],
            &staged,
        )?;
        let tree = git(&path, &["write-tree"], "")?;
        as_shown()?;
        if !content::changed(&path, &tree)?.is_empty() {
            return Err(Error::Conflict(
                "git was told to hide changes in this copy, look at the files again".into(),
            ));
        }
        if tree == git(&path, &["rev-parse", "HEAD^{tree}"], "")? {
            return Err(Error::Invalid("there is nothing new to commit".into()));
        }
        let parent = git(&path, &["rev-parse", "HEAD"], "")?;
        let commit = git(
            &path,
            &[
                "-c",
                &format!("user.name={}", author.name),
                "-c",
                &format!("user.email={}", author.email),
                "commit-tree",
                &tree,
                "-p",
                &parent,
                "-F",
                "-",
            ],
            message,
        )?;
        let branch = place.branch_ref();
        git(
            &path,
            &["update-ref", "-m", "commit", &branch, &commit, &parent],
            "",
        )?;
        if let Err(error) = git(&path, &["update-index", "-q", "--refresh"], "") {
            tracing::warn!(%error, "git cannot refresh its list of files");
        }
        Ok(commit)
    }

    pub fn discard(&self, task: &str) -> Result<()> {
        let place = self.find(task)?;
        let _turn = place.turn()?;
        place.discard()?;
        place.drop_empty_store()
    }

    pub fn held(&self) -> Result<Vec<Held>> {
        let mut held = Vec::new();
        for home in self.homes()? {
            let store = home.join(STORE);
            if !store.is_dir() {
                continue;
            }
            let bases = in_store(&store, &["for-each-ref", "--format=%(refname)", BASES], "")?;
            for task in bases.lines().filter_map(|name| name.strip_prefix(BASES)) {
                let place = Place::new(home.clone(), task);
                held.push(Held {
                    bytes: size(&place.path) + size(&place.marker("aside")),
                    branch: place.branch,
                    task: place.task,
                });
            }
        }
        Ok(held)
    }

    pub fn bytes(&self) -> u64 {
        size(&self.root)
    }

    fn homes(&self) -> Result<Vec<PathBuf>> {
        let mut homes = Vec::new();
        if !self.root.is_dir() {
            return Ok(homes);
        }
        for entry in std::fs::read_dir(&self.root)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                homes.push(entry.path());
            }
        }
        Ok(homes)
    }

    fn find(&self, task: &str) -> Result<Place> {
        named(task)?;
        for home in self.homes()? {
            let place = Place::new(home, task);
            if place.occupied()
                || place.marked(MAKING)
                || place.marked(REMOVING)
                || (place.store.is_dir() && place.has_base()?)
            {
                return Ok(place);
            }
        }
        Err(Error::NotFound(format!("worktree of task '{task}'")))
    }

    fn home_of(&self, user: &Path) -> Result<PathBuf> {
        let common = std::fs::canonicalize(git(
            user,
            &["rev-parse", "--path-format=absolute", "--git-common-dir"],
            "",
        )?)?;
        std::fs::create_dir_all(&self.root)?;
        let root = std::fs::canonicalize(&self.root)?;
        if root.starts_with(std::fs::canonicalize(user)?) || root.starts_with(&common) {
            return Err(Error::Invalid(format!(
                "{} is inside the repository",
                self.root.display()
            )));
        }
        let key = hex::encode(Sha256::digest(common.as_os_str().as_encoded_bytes()));
        Ok(self.root.join(&key[..16]))
    }
}

impl Place {
    fn new(home: PathBuf, task: &str) -> Self {
        Self {
            task: task.to_string(),
            store: home.join(STORE),
            path: home.join(task),
            home,
            branch: format!("lumen/{task}"),
            base: format!("{BASES}{task}"),
        }
    }

    fn prepare_store(&self, user: &Path) -> Result<()> {
        std::fs::create_dir_all(&self.store)?;
        let format = git(user, &["rev-parse", "--show-object-format"], "")?;
        self.in_store(&[
            "init",
            "--quiet",
            "--bare",
            "--template=",
            &format!("--object-format={format}"),
        ])?;
        self.in_store(&["config", "core.logAllRefUpdates", "true"])?;
        self.in_store(&["config", "core.longpaths", "true"])?;
        self.in_store(&["config", "gc.worktreePruneExpire", "never"])?;
        for name in FILE_SETTINGS {
            let value = git(user, &["config", "--default", "", "--get", name], "")?;
            if value.is_empty() {
                self.in_store(&["config", "--local", name, ""])?;
                self.in_store(&["config", "--local", "--unset-all", name])?;
            } else {
                self.in_store(&["config", "--local", name, &value])?;
            }
        }
        Ok(())
    }

    fn in_store(&self, args: &[&str]) -> Result<String> {
        in_store(&self.store, args, "")
    }

    fn has_base(&self) -> Result<bool> {
        let found = self.in_store(&["for-each-ref", "--count=1", &self.base])?;
        Ok(!found.is_empty())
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
        remove_if_there(std::fs::remove_dir_all(self.home.join(EMPTIED)))?;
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
        let tip = if self.store.is_dir() {
            self.tip()?
        } else {
            None
        };
        self.clear(tip.as_deref())
    }

    fn clear(&self, tip: Option<&str>) -> Result<()> {
        if self.marked(REMOVING) {
            remove_if_there(std::fs::remove_dir_all(self.marker("aside")))?;
        }
        if self.store.is_dir() {
            remove_if_there(std::fs::remove_dir_all(
                self.store.join("worktrees").join(&self.task),
            ))?;
            if let Some(tip) = tip {
                self.in_store(&["update-ref", "-d", &self.branch_ref(), tip])?;
            }
            self.in_store(&["update-ref", "-d", &self.base])?;
        }
        self.unmark(MAKING)?;
        self.unmark(REMOVING)
    }

    fn drop_empty_store(&self) -> Result<()> {
        if !self.store.is_dir() || !self.in_store(&["for-each-ref", "--count=1"])?.is_empty() {
            return Ok(());
        }
        let emptied = self.home.join(EMPTIED);
        std::fs::rename(&self.store, &emptied)?;
        remove_if_there(std::fs::remove_dir_all(emptied))
    }

    fn unsaved(&self, user: Option<&Path>, there: bool, tip: Option<&str>) -> Result<Vec<Unsaved>> {
        let mut unsaved = if there {
            self.unsaved_files()?
        } else {
            Vec::new()
        };
        unsaved.push(Unsaved::Commits(self.unpushed(user, tip)?));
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

    fn unpushed(&self, user: Option<&Path>, tip: Option<&str>) -> Result<Vec<String>> {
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
        let new = in_store(
            &self.store,
            &["rev-list", "--stdin"],
            &(wanted.join("\n") + "\n"),
        )?;
        Ok(new
            .lines()
            .filter(|commit| seen.contains(commit) && !user.is_some_and(|user| has(user, commit)))
            .map(str::to_string)
            .collect())
    }
}

fn named(task: &str) -> Result<()> {
    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    if task.is_empty() || task.len() > 64 || task.starts_with('-') || !task.chars().all(plain) {
        return Err(Error::Invalid(format!(
            "task name '{task}' must be 1 to 64 of a-z, 0-9 and '-', and not start with '-'"
        )));
    }
    Ok(())
}

fn has(user: &Path, commit: &str) -> bool {
    git(
        user,
        &["for-each-ref", "--count=1", "--contains", commit],
        "",
    )
    .is_ok_and(|found| !found.is_empty())
}

fn size(path: &Path) -> u64 {
    let mut bytes = 0;
    let mut open = vec![path.to_path_buf()];
    while let Some(path) = open.pop() {
        let Ok(found) = path.symlink_metadata() else {
            continue;
        };
        if !found.is_dir() {
            bytes += found.len();
        } else if let Ok(entries) = std::fs::read_dir(&path) {
            open.extend(entries.flatten().map(|entry| entry.path()));
        }
    }
    bytes
}

fn in_store(store: &Path, args: &[&str], input: &str) -> Result<String> {
    let folder = format!("--git-dir={}", store.display());
    let args: Vec<&str> = std::iter::once(folder.as_str())
        .chain(args.iter().copied())
        .collect();
    git(store, &args, input)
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
    let said = git_bytes(dir, args, input)?;
    let text = String::from_utf8_lossy(&said);
    Ok(text.trim_end_matches(['\n', '\r']).to_string())
}

pub(super) fn git_bytes(dir: &Path, args: &[&str], input: &str) -> Result<Vec<u8>> {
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
        return Ok(out.stdout);
    }
    let said = String::from_utf8_lossy(&out.stderr);
    let reason: Vec<&str> = said.split_whitespace().collect();
    Err(Error::Upstream(format!("git failed: {}", reason.join(" "))))
}
