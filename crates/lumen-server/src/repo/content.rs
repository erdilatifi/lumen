use std::collections::BTreeSet;
use std::fs::{self, File, Metadata};
use std::io::{self, ErrorKind, Read};
use std::path::Path;

use lumen_core::{Error, Result};
use sha2::{Digest, Sha256};

use super::worktree::git;

const ONLY_ITS_OWN_IGNORES: &str = "--exclude-per-directory=.gitignore";

pub fn fingerprint(dir: &Path, also: BTreeSet<String>) -> Result<String> {
    let mut names = also;
    names.extend(listed(git(
        dir,
        &[
            "ls-files",
            "-z",
            "--cached",
            "--others",
            ONLY_ITS_OWN_IGNORES,
        ],
        "",
    )?)?);
    let mut all = Sha256::new();
    for name in names {
        if let Some(state) = state(&dir.join(&name))? {
            all.update(Sha256::digest(&name));
            all.update(Sha256::digest(state));
        }
    }
    Ok(hex::encode(all.finalize()))
}

pub fn changed(dir: &Path, base: &str) -> Result<BTreeSet<String>> {
    let mut names = listed(git(
        dir,
        &[
            "diff",
            "--name-only",
            "-z",
            "--no-ext-diff",
            "--no-textconv",
            "--no-renames",
            base,
            "--",
        ],
        "",
    )?)?;
    names.extend(listed(git(
        dir,
        &["ls-files", "-z", "--others", ONLY_ITS_OWN_IGNORES],
        "",
    )?)?);
    Ok(names)
}

fn listed(names: String) -> Result<BTreeSet<String>> {
    if names.contains(char::REPLACEMENT_CHARACTER) {
        return Err(Error::Invalid(
            "a file name in this repository is not plain text, so its files cannot be compared"
                .into(),
        ));
    }
    Ok(names.split_terminator('\0').map(str::to_owned).collect())
}

fn state(place: &Path) -> io::Result<Option<Vec<u8>>> {
    let found = match fs::symlink_metadata(place) {
        Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            return Ok(None);
        }
        found => found?,
    };
    if found.is_symlink() {
        let target = fs::read_link(place)?;
        return Ok(Some(
            [b"link ", target.as_os_str().as_encoded_bytes()].concat(),
        ));
    }
    if found.is_dir() {
        return Ok(None);
    }
    if !found.is_file() {
        return Ok(Some(b"special".to_vec()));
    }
    let mut file = File::open(place)?;
    let mut content = Sha256::new();
    let mut part = vec![0; 64 * 1024];
    loop {
        match file.read(&mut part)? {
            0 => break,
            read => content.update(&part[..read]),
        }
    }
    let kind: &[u8] = if can_be_started(&found) {
        b"program "
    } else {
        b"file "
    };
    Ok(Some([kind, &content.finalize()].concat()))
}

#[cfg(unix)]
fn can_be_started(found: &Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    found.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn can_be_started(_: &Metadata) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::Path;

    use super::{changed, fingerprint};
    use crate::repo::worktree::git;

    fn repository() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let run = |args: &[&str]| git(dir.path(), args, "").unwrap();
        run(&["init", "--quiet"]);
        write(dir.path(), ".gitignore", "built\n");
        write(dir.path(), "kept", "one");
        run(&["add", "."]);
        run(&[
            "-c",
            "user.name=ana",
            "-c",
            "user.email=ana@example.com",
            "commit",
            "--quiet",
            "-m",
            "start",
        ]);
        dir
    }

    fn write(dir: &Path, name: &str, text: &str) {
        std::fs::write(dir.join(name), text).unwrap();
    }

    fn now(dir: &Path) -> String {
        fingerprint(dir, BTreeSet::new()).unwrap()
    }

    #[test]
    fn every_kind_of_change_gives_other_content() {
        let dir = repository();
        let dir = dir.path();
        let mut seen = BTreeSet::from([now(dir)]);
        let mut is_new = |what: &str| assert!(seen.insert(now(dir)), "{what}");
        write(dir, "kept", "two");
        is_new("changed");
        std::fs::remove_file(dir.join("kept")).unwrap();
        is_new("gone");
        std::fs::create_dir(dir.join("kept")).unwrap();
        write(dir, "kept/inside", "one");
        is_new("a folder in its place");
        write(dir, "added", "");
        is_new("added");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let program = std::fs::Permissions::from_mode(0o755);
            std::fs::set_permissions(dir.join("added"), program).unwrap();
            is_new("can be started");
            std::fs::remove_file(dir.join("added")).unwrap();
            std::os::unix::fs::symlink("elsewhere", dir.join("added")).unwrap();
            is_new("a link");
        }
    }

    #[test]
    fn the_same_files_give_the_same_content() {
        let dir = repository();
        let before = now(dir.path());
        write(dir.path(), "kept", "two");
        write(dir.path(), "kept", "one");
        write(dir.path(), "built", "by a command");
        assert_eq!(now(dir.path()), before);
    }

    #[test]
    fn a_commit_of_the_files_does_not_change_their_content() {
        let dir = repository();
        let dir = dir.path();
        std::fs::remove_file(dir.join("kept")).unwrap();
        std::fs::create_dir(dir.join("kept")).unwrap();
        write(dir, "kept/inside", "one");
        let before = now(dir);
        git(dir, &["add", "--all"], "").unwrap();
        assert_eq!(now(dir), before);
    }

    #[test]
    fn an_ignored_file_counts_once_the_task_wrote_it() {
        let dir = repository();
        let written = || BTreeSet::from(["built".to_owned()]);
        write(dir.path(), "built", "one");
        let before = fingerprint(dir.path(), written()).unwrap();
        write(dir.path(), "built", "two");
        assert_ne!(fingerprint(dir.path(), written()).unwrap(), before);
    }

    #[test]
    fn a_file_hidden_by_a_private_ignore_list_still_counts() {
        let dir = repository();
        std::fs::create_dir_all(dir.path().join(".git/info")).unwrap();
        write(dir.path(), ".git/info/exclude", "secret\n");
        let before = now(dir.path());
        write(dir.path(), "secret", "here");
        assert_ne!(now(dir.path()), before);
        assert_eq!(
            changed(dir.path(), "HEAD").unwrap(),
            BTreeSet::from(["secret".to_owned()])
        );
    }
}
