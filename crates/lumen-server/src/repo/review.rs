use std::collections::BTreeSet;
use std::ops::Range;
use std::path::Path;

use lumen_core::{Error, Result};

use super::content;
use super::worktree::{git, git_bytes};

const NOTHING: &str = "000000";
const FILE: &str = "100644";
const PROGRAM: &str = "100755";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Added,
    Deleted,
    Changed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Count {
    pub added: usize,
    pub removed: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedFile {
    pub path: String,
    pub kind: Kind,
    pub lines: Option<Count>,
    pub plain: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Both,
    Old,
    New,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub side: Side,
    pub text: String,
    pub ends: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub old: Range<usize>,
    pub new: Range<usize>,
    pub lines: Vec<Line>,
}

pub fn changed_files(dir: &Path, base: &str) -> Result<Vec<ChangedFile>> {
    let names = content::changed(dir, base)?;
    let said = git(
        dir,
        &[
            "diff",
            "--raw",
            "--numstat",
            "-z",
            "--no-ext-diff",
            "--no-textconv",
            "--no-renames",
            base,
            "--",
        ],
        "",
    )?;
    let mut files: Vec<ChangedFile> = Vec::new();
    let mut tokens = said.split_terminator('\0');
    while let Some(token) = tokens.next() {
        if let Some(modes) = token.strip_prefix(':') {
            let path = tokens.next().unwrap_or_default().to_owned();
            files.push(raw_entry(modes, path));
        } else if let [added, removed, path] = token.splitn(3, '\t').collect::<Vec<_>>()[..]
            && let Some(file) = files.iter_mut().find(|file| file.path == path)
        {
            file.lines = added
                .parse()
                .ok()
                .zip(removed.parse().ok())
                .map(|(added, removed)| Count { added, removed });
        }
    }
    let known: BTreeSet<String> = files.iter().map(|file| file.path.clone()).collect();
    for path in names.difference(&known) {
        files.push(untracked(dir, path)?);
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(files)
}

fn raw_entry(modes: &str, path: String) -> ChangedFile {
    let mut modes = modes.split(' ');
    let (old, new) = (
        modes.next().unwrap_or_default(),
        modes.next().unwrap_or_default(),
    );
    ChangedFile {
        path,
        kind: match (old, new) {
            (NOTHING, _) => Kind::Added,
            (_, NOTHING) => Kind::Deleted,
            _ => Kind::Changed,
        },
        lines: None,
        plain: [old, new]
            .iter()
            .all(|mode| [NOTHING, FILE, PROGRAM].contains(mode)),
    }
}

fn untracked(dir: &Path, path: &str) -> Result<ChangedFile> {
    let place = dir.join(path);
    let plain = place.symlink_metadata()?.is_file();
    let lines = if plain {
        text_of(&std::fs::read(place)?).map(|text| Count {
            added: text.lines().count(),
            removed: 0,
        })
    } else {
        None
    };
    Ok(ChangedFile {
        path: path.to_owned(),
        kind: Kind::Added,
        lines,
        plain,
    })
}

fn text_of(bytes: &[u8]) -> Option<&str> {
    std::str::from_utf8(bytes)
        .ok()
        .filter(|text| !text.contains('\0'))
}

pub fn before(dir: &Path, base: &str, path: &str) -> Result<Vec<u8>> {
    git_bytes(
        dir,
        &["cat-file", "--filters", &format!("{base}:{path}")],
        "",
    )
}

pub fn parts(dir: &Path, base: &str, file: &ChangedFile, now: &[u8]) -> Result<Vec<Part>> {
    if !file.plain || file.lines.is_none() {
        return Ok(Vec::new());
    }
    match file.kind {
        Kind::Added => Ok(text_of(now)
            .map(|t| whole(t, Side::New))
            .into_iter()
            .collect()),
        Kind::Deleted => {
            let old = before(dir, base, &file.path)?;
            Ok(text_of(&old)
                .map(|t| whole(t, Side::Old))
                .into_iter()
                .collect())
        }
        Kind::Changed => {
            let said = git(
                dir,
                &[
                    "-c",
                    "diff.suppressBlankEmpty=false",
                    "diff",
                    "--unified=3",
                    "--inter-hunk-context=0",
                    "--no-color",
                    "--no-ext-diff",
                    "--no-textconv",
                    "--no-renames",
                    base,
                    "--",
                    &format!(":(top,literal){}", file.path),
                ],
                "",
            )?;
            Ok(hunks(&said))
        }
    }
}

fn whole(text: &str, side: Side) -> Part {
    let mut lines: Vec<Line> = text
        .lines()
        .map(|text| Line {
            side,
            text: text.to_owned(),
            ends: true,
        })
        .collect();
    if let Some(last) = lines.last_mut() {
        last.ends = text.ends_with('\n');
    }
    let (old, new) = match side {
        Side::Old => (0..lines.len(), 0..0),
        _ => (0..0, 0..lines.len()),
    };
    Part { old, new, lines }
}

fn hunks(said: &str) -> Vec<Part> {
    let mut parts: Vec<Part> = Vec::new();
    for line in said.split('\n') {
        if let Some((old, new)) = line.strip_prefix("@@ -").and_then(ranges) {
            parts.push(Part {
                old,
                new,
                lines: Vec::new(),
            });
            continue;
        }
        let Some(part) = parts.last_mut() else {
            continue;
        };
        let side = match line.as_bytes().first() {
            Some(b' ') => Side::Both,
            Some(b'-') => Side::Old,
            Some(b'+') => Side::New,
            Some(b'\\') => {
                if let Some(last) = part.lines.last_mut() {
                    last.ends = false;
                }
                continue;
            }
            _ => continue,
        };
        part.lines.push(Line {
            side,
            text: line[1..].to_owned(),
            ends: true,
        });
    }
    parts
}

fn ranges(header: &str) -> Option<(Range<usize>, Range<usize>)> {
    let (old, rest) = header.split_once(" +")?;
    let (new, _) = rest.split_once(" @@")?;
    Some((range(old)?, range(new)?))
}

fn range(written: &str) -> Option<Range<usize>> {
    let (start, length) = match written.split_once(',') {
        Some((start, length)) => (start.parse::<usize>().ok()?, length.parse().ok()?),
        None => (written.parse().ok()?, 1),
    };
    let start = if length == 0 { start } else { start - 1 };
    Some(start..start + length)
}

pub fn without(
    old: &[u8],
    now: &[u8],
    parts: &[Part],
    refused: &BTreeSet<usize>,
) -> Result<Vec<u8>> {
    let only_whole =
        || Error::Invalid("this file can only be accepted or refused as a whole".into());
    if refused.is_empty() || refused.iter().any(|index| *index >= parts.len()) {
        return Err(Error::Invalid("choose parts that this file has".into()));
    }
    let old = lines_of(old).ok_or_else(only_whole)?;
    let now = lines_of(now).ok_or_else(only_whole)?;
    let mut kept = String::new();
    let mut next = 0;
    for (index, part) in parts.iter().enumerate() {
        if !fits(&old, &part.old, part, Side::Old) || !fits(&now, &part.new, part, Side::New) {
            return Err(only_whole());
        }
        kept.extend(now[next..part.new.start].iter().copied());
        if refused.contains(&index) {
            kept.extend(old[part.old.clone()].iter().copied());
        } else {
            kept.extend(now[part.new.clone()].iter().copied());
        }
        next = part.new.end;
    }
    kept.extend(now[next..].iter().copied());
    Ok(kept.into_bytes())
}

fn lines_of(bytes: &[u8]) -> Option<Vec<&str>> {
    Some(text_of(bytes)?.split_inclusive('\n').collect())
}

fn fits(all: &[&str], at: &Range<usize>, part: &Part, side: Side) -> bool {
    let bare = |line: &str| line.trim_end_matches(['\n', '\r']).to_owned();
    let shown = part
        .lines
        .iter()
        .filter(|line| line.side == Side::Both || line.side == side)
        .map(|line| bare(&line.text));
    all.get(at.clone())
        .is_some_and(|there| there.iter().map(|line| bare(line)).eq(shown))
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: &str = "1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n12\n";

    fn repository() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let run = |args: &[&str]| git(dir.path(), args, "").unwrap();
        run(&["init", "--quiet"]);
        run(&["config", "core.autocrlf", "false"]);
        write(&dir, "numbers", START);
        write(&dir, "gone", "one\ntwo\n");
        write(&dir, "bytes", "a\0b");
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

    fn write(dir: &tempfile::TempDir, name: &str, text: &str) {
        std::fs::write(dir.path().join(name), text).unwrap();
    }

    fn file(dir: &tempfile::TempDir, name: &str) -> ChangedFile {
        let files = changed_files(dir.path(), "HEAD").unwrap();
        files.into_iter().find(|file| file.path == name).unwrap()
    }

    fn parts_of(dir: &tempfile::TempDir, name: &str) -> Vec<Part> {
        let now = std::fs::read(dir.path().join(name)).unwrap_or_default();
        parts(dir.path(), "HEAD", &file(dir, name), &now).unwrap()
    }

    fn refuse(dir: &tempfile::TempDir, name: &str, refused: &[usize]) -> Result<String> {
        let now = std::fs::read(dir.path().join(name)).unwrap();
        let old = before(dir.path(), "HEAD", name).unwrap();
        without(
            &old,
            &now,
            &parts_of(dir, name),
            &refused.iter().copied().collect(),
        )
        .map(|bytes| String::from_utf8(bytes).unwrap())
    }

    #[test]
    fn every_kind_of_change_is_listed_with_its_lines() {
        let dir = repository();
        write(&dir, "numbers", &START.replace("2\n3\n", "two\n"));
        write(&dir, "new file", "a\nb\nc");
        write(&dir, "bytes", "a\0c");
        std::fs::remove_file(dir.path().join("gone")).unwrap();
        let seen: Vec<_> = changed_files(dir.path(), "HEAD")
            .unwrap()
            .into_iter()
            .map(|f| {
                (
                    f.path,
                    f.kind,
                    f.lines.map(|l| (l.added, l.removed)),
                    f.plain,
                )
            })
            .collect();
        assert_eq!(
            seen,
            [
                ("bytes".into(), Kind::Changed, None, true),
                ("gone".into(), Kind::Deleted, Some((0, 2)), true),
                ("new file".into(), Kind::Added, Some((3, 0)), true),
                ("numbers".into(), Kind::Changed, Some((1, 2)), true),
            ]
        );
        assert!(parts_of(&dir, "bytes").is_empty());
        assert_eq!(parts_of(&dir, "gone")[0].old, 0..2);
        assert_eq!(parts_of(&dir, "new file")[0].lines[2].text, "c");
    }

    #[test]
    fn only_the_refused_part_goes_back() {
        let dir = repository();
        let both = START
            .replace("1\n2\n", "one\n2\n")
            .replace("12\n", "12\n13");
        write(&dir, "numbers", &both);
        assert_eq!(parts_of(&dir, "numbers").len(), 2);
        assert_eq!(
            refuse(&dir, "numbers", &[0]).unwrap(),
            START.replace("12\n", "12\n13")
        );
        assert_eq!(
            refuse(&dir, "numbers", &[1]).unwrap(),
            START.replace("1\n2\n", "one\n2\n")
        );
        assert_eq!(refuse(&dir, "numbers", &[0, 1]).unwrap(), START);
        assert!(refuse(&dir, "numbers", &[2]).is_err());
        assert!(refuse(&dir, "numbers", &[]).is_err());
    }

    #[test]
    fn a_file_that_was_emptied_or_filled_goes_back() {
        let dir = repository();
        write(&dir, "gone", "");
        assert_eq!(refuse(&dir, "gone", &[0]).unwrap(), "one\ntwo\n");
        write(&dir, "gone", "one\nmore\ntwo\n");
        assert_eq!(refuse(&dir, "gone", &[0]).unwrap(), "one\ntwo\n");
    }

    #[test]
    fn line_endings_of_the_checkout_are_kept() {
        let dir = repository();
        git(dir.path(), &["config", "core.autocrlf", "true"], "").unwrap();
        let windows = START.replace('\n', "\r\n");
        write(&dir, "numbers", &windows.replace("5\r\n", "five\r\n"));
        assert_eq!(refuse(&dir, "numbers", &[0]).unwrap(), windows);
    }

    #[test]
    fn a_part_that_does_not_fit_the_file_changes_nothing() {
        let dir = repository();
        write(&dir, "numbers", &START.replace("5\n", "five\n"));
        let shown = parts_of(&dir, "numbers");
        let other = START.replace("5\n", "other\n");
        let refused = BTreeSet::from([0]);
        assert!(without(START.as_bytes(), other.as_bytes(), &shown, &refused).is_err());
    }
}
