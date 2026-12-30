use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use lumen_core::Error;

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
        self.worktrees.remove(Some(&self.repo), task).unwrap()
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
    assert!(f.worktrees.remove(Some(&f.repo), "moved").is_err());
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
        let removed = f.worktrees.remove(Some(repo), "task").unwrap();
        assert_eq!(removed, Cleanup::Removed);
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
    assert!(f.worktrees.remove(Some(&f.repo), "never").is_err());
    assert!(f.worktrees.create(f.repo.parent().unwrap(), "a").is_err());
}

impl Fixture {
    fn home(&self, made: &Worktree) -> PathBuf {
        made.path.parent().unwrap().to_path_buf()
    }

    fn store(&self, made: &Worktree) -> PathBuf {
        self.home(made).join("repo.git")
    }
}

#[test]
fn a_half_made_worktree_is_made_again() {
    for folder_left in [true, false] {
        let fixture = Fixture::new();
        let made = fixture.create("t");
        std::fs::write(fixture.home(&made).join("t.making"), "").unwrap();
        std::fs::write(
            fixture.store(&made).join("worktrees/t/locked"),
            "initializing",
        )
        .unwrap();
        if folder_left {
            std::fs::remove_file(made.path.join("a.txt")).unwrap();
        } else {
            std::fs::remove_dir_all(&made.path).unwrap();
        }
        let again = fixture.create("t");
        assert!(again.path.join("a.txt").is_file());
        assert_eq!(fixture.remove("t"), Cleanup::Removed);
    }
}

#[test]
fn a_removal_that_stopped_half_way_is_finished() {
    let fixture = Fixture::new();
    let made = fixture.create("t");
    let home = fixture.home(&made);
    std::fs::write(home.join("t.removing"), "").unwrap();
    std::fs::rename(&made.path, home.join("t.aside")).unwrap();
    std::fs::remove_file(home.join("t.aside/a.txt")).unwrap();
    assert_eq!(fixture.remove("t"), Cleanup::Removed);
    assert!(!home.join("t.aside").exists());
    assert!(!home.join("t.removing").exists());
    fixture.create("t");
}

#[test]
fn work_done_after_a_removal_stopped_is_still_kept() {
    let fixture = Fixture::new();
    let made = fixture.create("t");
    std::fs::write(fixture.home(&made).join("t.removing"), "").unwrap();
    std::fs::write(made.path.join("late.txt"), "late\n").unwrap();
    assert!(matches!(fixture.remove("t"), Cleanup::Kept(_)));
    assert!(made.path.join("late.txt").is_file());
}

#[test]
fn locks_left_by_a_crash_do_not_block_the_task() {
    let fixture = Fixture::new();
    let made = fixture.create("t");
    let store = fixture.store(&made);
    for name in [
        "config.lock",
        "refs/heads/lumen/t.lock",
        "refs/lumen/base/t.lock",
    ] {
        age(&store.join(name));
    }
    assert_eq!(fixture.remove("t"), Cleanup::Removed);
    fixture.create("t");
}

#[test]
fn commits_stay_when_the_folder_was_removed_by_hand() {
    let fixture = Fixture::new();
    let made = fixture.create("t");
    git(&made.path, &["switch", "--quiet", "--detach"]);
    let lost = commit(&made.path, "detached\n");
    std::fs::remove_dir_all(&made.path).unwrap();
    assert_eq!(
        fixture.remove("t"),
        Cleanup::Kept(vec![Unsaved::Commits(vec![lost])])
    );
}

#[test]
fn a_folder_lumen_did_not_make_is_not_removed() {
    let fixture = Fixture::new();
    let made = fixture.create("t");
    assert_eq!(fixture.remove("t"), Cleanup::Removed);
    std::fs::create_dir(&made.path).unwrap();
    std::fs::write(made.path.join("mine.txt"), "mine\n").unwrap();
    assert!(fixture.worktrees.remove(Some(&fixture.repo), "t").is_err());
    assert!(fixture.worktrees.create(&fixture.repo, "t").is_err());
    assert!(made.path.join("mine.txt").is_file());
}

#[test]
fn a_task_nobody_made_is_not_found() {
    let fixture = Fixture::new();
    assert!(fixture.worktrees.remove(Some(&fixture.repo), "t").is_err());
    fixture.create("u");
    assert!(fixture.worktrees.remove(Some(&fixture.repo), "t").is_err());
}

#[cfg(unix)]
fn link(to: &Path, at: &Path) {
    std::os::unix::fs::symlink(to, at).unwrap();
}

#[cfg(windows)]
fn link(to: &Path, at: &Path) {
    let made = Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .args([at, to])
        .output()
        .unwrap();
    assert!(made.status.success(), "{made:?}");
}

#[test]
fn a_link_is_never_followed_out_of_the_worktree() {
    let fixture = Fixture::new();
    let outside = tempfile::tempdir().unwrap();
    let precious = outside.path().join("precious.txt");
    std::fs::write(&precious, "keep\n").unwrap();

    let made = fixture.create("inside");
    link(outside.path(), &made.path.join("away"));
    assert!(matches!(fixture.remove("inside"), Cleanup::Kept(_)));

    let made = fixture.create("instead");
    std::fs::remove_dir_all(&made.path).unwrap();
    link(outside.path(), &made.path);
    assert!(
        fixture
            .worktrees
            .remove(Some(&fixture.repo), "instead")
            .is_err()
    );

    assert_eq!(std::fs::read_to_string(precious).unwrap(), "keep\n");
}

#[test]
fn filters_and_monitors_of_the_repository_do_not_run() {
    let fixture = Fixture::new();
    let proof = fixture._dir.path().join("ran");
    let run = format!("touch '{}'", proof.display().to_string().replace('\\', "/"));
    for key in [
        "filter.x.smudge",
        "filter.x.clean",
        "core.fsmonitor",
        "uploadpack.packObjectsHook",
    ] {
        git(&fixture.repo, &["config", key, &run]);
    }
    std::fs::write(fixture.repo.join(".git/info/attributes"), "* filter=x\n").unwrap();
    fixture.create("t");
    assert_eq!(fixture.remove("t"), Cleanup::Removed);
    assert!(!proof.exists());
}

#[test]
fn long_paths_and_spaces_work() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("my repo");
    std::fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "--quiet", "--initial-branch=main"]);
    git(&repo, &["config", "core.longpaths", "true"]);
    let deep: PathBuf = std::iter::repeat_n("a folder with spaces", 12).collect();
    std::fs::create_dir_all(repo.join(&deep)).unwrap();
    std::fs::write(repo.join(&deep).join("f.txt"), "deep\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "--quiet", "-m", "first"]);
    let worktrees = Worktrees::new(&dir.path().join("lumen data")).unwrap();
    let made = worktrees.create(&repo, "t").unwrap();
    assert!(made.path.join(&deep).join("f.txt").is_file());
    let removed = worktrees.remove(Some(&repo), "t").unwrap();
    assert_eq!(removed, Cleanup::Removed);
    assert!(!made.path.exists());
}

#[cfg(windows)]
#[test]
fn a_locked_file_keeps_the_whole_worktree() {
    use std::os::windows::fs::OpenOptionsExt;

    let fixture = Fixture::new();
    let made = fixture.create("t");
    let held = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(made.path.join("a.txt"))
        .unwrap();
    assert!(fixture.worktrees.remove(Some(&fixture.repo), "t").is_err());
    assert!(made.path.join("a.txt").is_file());
    assert!(made.path.join(".gitignore").is_file());
    drop(held);
    assert_eq!(fixture.remove("t"), Cleanup::Removed);
}

fn age(lock: &Path) {
    let file = std::fs::File::create(lock).unwrap();
    let old = std::time::SystemTime::now() - Duration::from_secs(3600);
    file.set_modified(old).unwrap();
}

#[test]
fn a_fresh_lock_is_left_alone() {
    let fixture = Fixture::new();
    let made = fixture.create("t");
    for name in ["config.lock", "packed-refs.lock"] {
        let lock = fixture.store(&made).join(name);
        std::fs::write(&lock, "").unwrap();
        for refused in [
            fixture.worktrees.remove(Some(&fixture.repo), "t").map(drop),
            fixture.worktrees.create(&fixture.repo, "u").map(drop),
        ] {
            assert!(matches!(refused, Err(Error::Conflict(_))), "{refused:?}");
        }
        assert!(lock.is_file());
        age(&lock);
        fixture.create("u");
        assert!(!lock.exists());
        assert_eq!(fixture.remove("u"), Cleanup::Removed);
    }
}

#[test]
fn removing_one_task_keeps_the_commits_of_another_whose_folder_is_gone() {
    let fixture = Fixture::new();
    let made = fixture.create("t");
    fixture.create("u");
    git(&made.path, &["switch", "--quiet", "--detach"]);
    let lost = commit(&made.path, "detached\n");
    std::fs::remove_dir_all(&made.path).unwrap();
    assert_eq!(fixture.remove("u"), Cleanup::Removed);
    assert_eq!(
        fixture.remove("t"),
        Cleanup::Kept(vec![Unsaved::Commits(vec![lost])])
    );
}

#[test]
fn what_is_held_is_listed_with_its_size() {
    let fixture = Fixture::new();
    assert!(fixture.worktrees.held().unwrap().is_empty());
    let made = fixture.create("t");
    fixture.create("u");
    std::fs::write(made.path.join("large.bin"), vec![0; 5000]).unwrap();
    let held = fixture.worktrees.held().unwrap();
    let [t, u] = held.as_slice() else {
        panic!("{held:?}");
    };
    assert_eq!((t.task.as_str(), t.branch.as_str()), ("t", "lumen/t"));
    assert_eq!(t.bytes, u.bytes + 5000);
    assert!(fixture.worktrees.bytes() > t.bytes + u.bytes);
}

#[test]
fn discarding_removes_unsaved_work_of_this_task_only() {
    let fixture = Fixture::new();
    let made = fixture.create("t");
    let other = fixture.create("u");
    commit(&made.path, "work\n");
    std::fs::write(made.path.join("late.txt"), "late\n").unwrap();
    std::fs::write(other.path.join("kept.txt"), "kept\n").unwrap();
    fixture.worktrees.discard("t").unwrap();
    assert!(!made.path.exists());
    assert!(fixture.worktrees.discard("t").is_err());
    assert!(other.path.join("kept.txt").is_file());
    assert_eq!(fixture.worktrees.held().unwrap().len(), 1);
}

#[test]
fn a_copy_that_lost_its_link_to_git_can_still_be_discarded() {
    let fixture = Fixture::new();
    let made = fixture.create("t");
    std::fs::remove_file(made.path.join(".git")).unwrap();
    let refused = fixture.worktrees.remove(Some(&fixture.repo), "t");
    assert!(refused.is_err());
    fixture.worktrees.discard("t").unwrap();
    assert!(!made.path.exists());
}

#[test]
fn the_last_removal_frees_the_shared_history() {
    let fixture = Fixture::new();
    let made = fixture.create("t");
    fixture.create("u");
    let store = fixture.store(&made);
    assert_eq!(fixture.remove("t"), Cleanup::Removed);
    assert!(store.is_dir());
    assert_eq!(fixture.remove("u"), Cleanup::Removed);
    assert!(!store.exists());
    assert_eq!(fixture.worktrees.bytes(), 0);
    fixture.create("t");
}

#[test]
fn without_the_repository_every_commit_counts_as_unsaved() {
    let fixture = Fixture::new();
    let made = fixture.create("t");
    let work = commit(&made.path, "work\n");
    git(
        &fixture.repo,
        &[
            "fetch",
            "--quiet",
            &made.path.display().to_string(),
            "HEAD:taken",
        ],
    );
    let kept = Cleanup::Kept(vec![Unsaved::Commits(vec![work])]);
    assert_eq!(fixture.worktrees.remove(None, "t").unwrap(), kept);
    std::fs::remove_dir_all(&fixture.repo).unwrap();
    assert_eq!(
        fixture.worktrees.remove(Some(&fixture.repo), "t").unwrap(),
        kept
    );
}
