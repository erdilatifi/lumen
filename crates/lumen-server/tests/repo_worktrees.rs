use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use lumen_server::repo::worktree::{Cleanup, Unsaved, Worktree, Worktrees};

type Change<'a> = &'a dyn Fn(&Path);

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(dir)
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "protocol.file.allow=always",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

fn snapshot(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut open = vec![dir.to_path_buf()];
    while let Some(dir) = open.pop() {
        found.insert(dir.clone(), Vec::new());
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                open.push(path);
            } else {
                found.insert(path.clone(), std::fs::read(&path).unwrap());
            }
        }
    }
    found
}

struct Fixture {
    _dir: tempfile::TempDir,
    repo: PathBuf,
    worktrees: Worktrees,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("repo");
        std::fs::create_dir(&repo).unwrap();
        git(&repo, &["init", "--quiet", "--initial-branch=main"]);
        git(&repo, &["config", "core.autocrlf", "false"]);
        std::fs::write(repo.join("a.txt"), "one\n").unwrap();
        std::fs::write(repo.join(".gitignore"), "*.log\n").unwrap();
        git(&repo, &["add", "."]);
        git(&repo, &["commit", "--quiet", "-m", "first"]);
        std::fs::write(repo.join("a.txt"), "changed, not saved\n").unwrap();
        std::fs::write(repo.join("staged.txt"), "staged\n").unwrap();
        git(&repo, &["add", "staged.txt"]);
        std::fs::write(repo.join("new.txt"), "untracked\n").unwrap();
        let worktrees = Worktrees::new(&dir.path().join("data")).unwrap();
        Self {
            _dir: dir,
            repo,
            worktrees,
        }
    }

    fn create(&self, task: &str) -> Worktree {
        self.worktrees.create(&self.repo, task).unwrap()
    }

    fn remove(&self, task: &str) -> Cleanup {
        self.worktrees.remove(&self.repo, task).unwrap()
    }
}

fn commit(dir: &Path, text: &str) -> String {
    std::fs::write(dir.join("a.txt"), text).unwrap();
    git(dir, &["commit", "--quiet", "-a", "-m", text]);
    git(dir, &["rev-parse", "HEAD"])
}

#[test]
fn the_copy_of_the_user_stays_the_same_byte_for_byte() {
    let f = Fixture::new();
    let before = snapshot(&f.repo);
    let tree = f.create("task-1");
    assert_eq!(std::fs::read(tree.path.join("a.txt")).unwrap(), b"one\n");
    assert!(!tree.path.join("new.txt").exists());
    std::fs::write(tree.path.join("made.txt"), "x").unwrap();
    git(&tree.path, &["add", "."]);
    commit(&tree.path, "two");
    git(&tree.path, &["gc", "--quiet"]);
    assert!(matches!(f.remove("task-1"), Cleanup::Kept(_)));
    f.create("task-2");
    assert_eq!(f.remove("task-2"), Cleanup::Removed);
    assert!(snapshot(&f.repo) == before, "the repository changed");
}

#[test]
fn each_task_has_its_own_worktree_and_an_unused_one_is_removed() {
    let f = Fixture::new();
    let (one, two) = (f.create("one"), f.create("two"));
    assert_ne!(one.path, two.path);
    assert_eq!(one.base, git(&f.repo, &["rev-parse", "HEAD"]));
    assert_eq!(git(&one.path, &["branch", "--show-current"]), "lumen/one");
    commit(&one.path, "from one");
    assert_eq!(std::fs::read(two.path.join("a.txt")).unwrap(), b"one\n");
    assert!(f.worktrees.create(&f.repo, "one").is_err());
    assert_eq!(f.remove("two"), Cleanup::Removed);
    assert!(!two.path.exists() && one.path.exists());
    f.create("two");
}

#[test]
fn a_worktree_writes_line_ends_as_the_repository_asks() {
    let f = Fixture::new();
    for (task, setting, expected) in [("windows", "true", "one\r\n"), ("unix", "false", "one\n")] {
        git(&f.repo, &["config", "core.autocrlf", setting]);
        let tree = f.create(task);
        assert_eq!(
            std::fs::read_to_string(tree.path.join("a.txt")).unwrap(),
            expected
        );
        assert_eq!(f.remove(task), Cleanup::Removed);
    }
    git(&f.repo, &["config", "--unset", "core.autocrlf"]);
    git(&f.repo, &["config", "core.eol", "crlf"]);
    std::fs::write(f.repo.join(".gitattributes"), "a.txt text\n").unwrap();
    git(&f.repo, &["add", ".gitattributes"]);
    git(&f.repo, &["commit", "--quiet", "-m", "attributes"]);
    assert_eq!(
        std::fs::read(f.create("eol").path.join("a.txt")).unwrap(),
        b"one\r\n"
    );
}

#[test]
fn unsaved_files_keep_the_worktree() {
    let edited = |tree: &Path| std::fs::write(tree.join("a.txt"), "edit\n").unwrap();
    let cases: [(&str, Change, Unsaved); 6] = [
        ("edited", &edited, Unsaved::Changed(vec!["a.txt".into()])),
        (
            "staged",
            &|tree| {
                edited(tree);
                git(tree, &["add", "."]);
            },
            Unsaved::Changed(vec!["a.txt".into()]),
        ),
        (
            "untracked",
            &|tree| {
                git(tree, &["config", "status.showUntrackedFiles", "no"]);
                std::fs::create_dir(tree.join("dir")).unwrap();
                std::fs::write(tree.join("dir/new é.txt"), "n").unwrap();
            },
            Unsaved::Changed(vec!["dir/new é.txt".into()]),
        ),
        (
            "ignored",
            &|tree| std::fs::write(tree.join("run.log"), "n").unwrap(),
            Unsaved::Ignored(vec!["run.log".into()]),
        ),
        (
            "assumed",
            &|tree| {
                git(tree, &["update-index", "--assume-unchanged", "a.txt"]);
                edited(tree);
            },
            Unsaved::Hidden(vec!["a.txt".into()]),
        ),
        (
            "skipped",
            &|tree| {
                git(tree, &["update-index", "--skip-worktree", "a.txt"]);
                edited(tree);
            },
            Unsaved::Hidden(vec!["a.txt".into()]),
        ),
    ];
    let f = Fixture::new();
    for (task, change, expected) in cases {
        let tree = f.create(task);
        change(&tree.path);
        let before = snapshot(&tree.path);
        assert_eq!(f.remove(task), Cleanup::Kept(vec![expected]), "{task}");
        assert!(snapshot(&tree.path) == before, "{task}");
    }
}

#[test]
fn commits_the_user_does_not_have_keep_the_worktree() {
    let f = Fixture::new();
    let cases: [(&str, Change); 4] = [
        ("branch", &|_| {}),
        ("reset", &|tree| {
            git(tree, &["reset", "--quiet", "--hard", "HEAD~1"]);
        }),
        ("detached", &|tree| {
            git(tree, &["checkout", "--quiet", "--detach"]);
            git(tree, &["branch", "--quiet", "-D", "lumen/detached"]);
        }),
        ("other", &|tree| {
            git(tree, &["checkout", "--quiet", "-b", "mine"]);
            git(tree, &["branch", "--quiet", "-D", "lumen/other"]);
            git(tree, &["reset", "--quiet", "--hard", "HEAD~1"]);
        }),
    ];
    for (task, change) in cases {
        let tree = f.create(task);
        let made = commit(&tree.path, task);
        change(&tree.path);
        assert_eq!(
            f.remove(task),
            Cleanup::Kept(vec![Unsaved::Commits(vec![made])]),
            "{task}"
        );
        assert!(tree.path.join("a.txt").exists());
    }
}

#[test]
fn a_worktree_is_removed_once_the_user_has_its_commits() {
    let f = Fixture::new();
    let tree = f.create("done");
    let made = commit(&tree.path, "work");
    assert!(matches!(f.remove("done"), Cleanup::Kept(_)));
    let from = tree.path.display().to_string();
    git(&f.repo, &["fetch", "--quiet", &from, "HEAD"]);
    assert!(matches!(f.remove("done"), Cleanup::Kept(_)));
    git(&f.repo, &["branch", "taken", &made]);
    assert_eq!(f.remove("done"), Cleanup::Removed);
    assert!(!tree.path.exists());
    assert_eq!(git(&f.repo, &["rev-parse", "taken"]), made);
}

#[test]
fn a_stash_outlives_the_worktree() {
    let f = Fixture::new();
    let tree = f.create("stash");
    std::fs::write(tree.path.join("a.txt"), "put away\n").unwrap();
    git(&tree.path, &["stash", "--quiet"]);
    assert_eq!(f.remove("stash"), Cleanup::Removed);
    let next = f.create("next");
    assert_eq!(git(&next.path, &["show", "stash@{0}:a.txt"]), "put away");
}

#[test]
fn a_worktree_that_points_elsewhere_is_not_touched() {
    let f = Fixture::new();
    let tree = f.create("moved");
    let elsewhere = f.repo.join(".git").display().to_string();
    std::fs::write(tree.path.join(".git"), format!("gitdir: {elsewhere}\n")).unwrap();
    assert!(f.worktrees.remove(&f.repo, "moved").is_err());
    assert!(tree.path.join("a.txt").exists());
}

#[test]
fn hooks_of_the_user_do_not_run() {
    let f = Fixture::new();
    let hooks = f.repo.join(".git/hooks");
    std::fs::create_dir_all(&hooks).unwrap();
    let hook = hooks.join("post-checkout");
    std::fs::write(&hook, "#!/bin/sh\ntouch hook-ran\n").unwrap();
    #[cfg(unix)]
    std::fs::set_permissions(&hook, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    assert!(!f.create("hook").path.join("hook-ran").exists());
}

#[test]
fn a_shallow_copy_and_a_linked_copy_work() {
    let f = Fixture::new();
    git(&f.repo, &["commit", "--quiet", "-m", "second"]);
    let shallow = f.repo.with_file_name("shallow");
    let linked = f.repo.with_file_name("linked");
    let url = format!("file://{}", f.repo.display());
    git(
        f.repo.parent().unwrap(),
        &["clone", "--quiet", "--depth=1", &url, "shallow"],
    );
    git(
        &f.repo,
        &["worktree", "add", "--quiet", "-b", "side", "../linked"],
    );
    let side = commit(&linked, "side");
    for (repo, head) in [
        (&shallow, git(&f.repo, &["rev-parse", "main"])),
        (&linked, side),
    ] {
        let before = snapshot(repo);
        let tree = f.worktrees.create(repo, "task").unwrap();
        assert_eq!(tree.base, head);
        assert_eq!(f.worktrees.remove(repo, "task").unwrap(), Cleanup::Removed);
        assert!(snapshot(repo) == before);
    }
}

#[test]
fn unsafe_names_and_places_are_refused() {
    let f = Fixture::new();
    for name in ["", "../up", "A", "a b", "-x", "a/b", "é", &"a".repeat(65)] {
        assert!(f.worktrees.create(&f.repo, name).is_err(), "{name}");
    }
    let before = snapshot(&f.repo);
    let folder = f.repo.join(".git");
    let inside = Worktrees::new(&folder).unwrap();
    assert!(inside.create(&f.repo, "a").is_err());
    assert!(snapshot(&f.repo) == before);
    assert!(f.worktrees.remove(&f.repo, "never").is_err());
    assert!(f.worktrees.create(f.repo.parent().unwrap(), "a").is_err());
}
