use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures::FutureExt;
use futures::future::BoxFuture;
use ignore::WalkBuilder;
use lumen_actions::{Action, Class, Tool};
use lumen_core::Result;
use lumen_ingest::load::decode_text;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::files::{MAX_FILE_BYTES, read_bytes};
use super::{
    AgentTool, Backs, Outcome, ProjectFolder, Proposal, ReadProjectFile, Writer, blocking, content,
    details, input, item,
};

const MAX_HITS: usize = 100;
const MAX_LINE_CHARS: usize = 200;
const MAX_FILES: usize = 20_000;
const MAX_TIME: Duration = Duration::from_secs(10);
const MAX_SEARCHED_BYTES: u64 = 1024 * 1024;

pub struct FindCode {
    folder: ProjectFolder,
    limits: Limits,
}

#[derive(Clone, Copy)]
pub(super) struct Limits {
    pub(super) files: usize,
    pub(super) time: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            files: MAX_FILES,
            time: MAX_TIME,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Query {
    text: String,
}

#[derive(Default)]
struct Found {
    hits: Vec<String>,
    files: usize,
    too_large: usize,
    skipped: usize,
    more: bool,
    ended: Option<String>,
}

impl Found {
    fn add(&mut self, hit: String) {
        if self.hits.len() < MAX_HITS {
            self.hits.push(hit);
        } else {
            self.more = true;
        }
    }

    fn stopped(&self) -> bool {
        self.more || self.ended.is_some()
    }

    fn check_time(&mut self, started: Instant, limit: Duration) {
        if self.ended.is_none() && started.elapsed() >= limit {
            self.ended = Some(format!(
                "the search stopped after {} seconds",
                limit.as_secs()
            ));
        }
    }

    fn report(self) -> String {
        let mut text = if self.hits.is_empty() {
            "nothing found".to_owned()
        } else {
            self.hits.join("\n")
        };
        if self.more {
            text.push_str("\n[there is more; search for something narrower]");
        }
        if let Some(ended) = self.ended {
            text.push_str(&format!("\n[{ended}; the rest was not searched]"));
        }
        if self.skipped > 0 {
            text.push_str(&format!(
                "\n[files that could not be searched: {}]",
                self.skipped
            ));
        }
        if self.too_large > 0 {
            text.push_str(&format!(
                "\n[files too large to search: {}]",
                self.too_large
            ));
        }
        text
    }
}

impl FindCode {
    pub fn new(folder: ProjectFolder) -> Self {
        Self {
            folder,
            limits: Limits::default(),
        }
    }

    #[cfg(test)]
    pub(super) fn within(folder: ProjectFolder, limits: Limits) -> Self {
        Self { folder, limits }
    }

    fn find(&self, wanted: &str) -> Found {
        let wanted = wanted.to_lowercase();
        let mut found = Found::default();
        let walk = WalkBuilder::new(self.folder.root())
            .parents(false)
            .git_global(false)
            .git_exclude(false)
            .require_git(false)
            .follow_links(false)
            .sort_by_file_path(Path::cmp)
            .build();
        let started = Instant::now();
        for entry in walk {
            found.check_time(started, self.limits.time);
            if found.stopped() {
                break;
            }
            let Ok(entry) = entry else {
                found.skipped += 1;
                continue;
            };
            if !entry.file_type().is_some_and(|kind| kind.is_file()) {
                continue;
            }
            if found.files == self.limits.files {
                found.ended = Some(format!(
                    "only the first {} files were searched",
                    self.limits.files
                ));
                break;
            }
            found.files += 1;
            let Some((real, name)) = self.checked(entry.path()) else {
                found.skipped += 1;
                continue;
            };
            if name.to_lowercase().contains(&wanted) {
                found.add(name.clone());
            }
            if entry
                .metadata()
                .is_ok_and(|data| data.len() > MAX_SEARCHED_BYTES)
            {
                found.too_large += 1;
                continue;
            }
            let Ok(bytes) = read_bytes(&real) else {
                found.skipped += 1;
                continue;
            };
            let Some(text) = decode_text(&bytes) else {
                continue;
            };
            for (number, line) in text.lines().enumerate() {
                found.check_time(started, self.limits.time);
                if found.stopped() {
                    break;
                }
                if line.to_lowercase().contains(&wanted) {
                    let shown = &line[..line
                        .char_indices()
                        .nth(MAX_LINE_CHARS)
                        .map_or(line.len(), |(end, _)| end)];
                    found.add(format!("{name}:{}: {shown}", number + 1));
                }
            }
        }
        found
    }

    fn checked(&self, path: &Path) -> Option<(PathBuf, String)> {
        let parts: Option<Vec<&str>> = path
            .strip_prefix(self.folder.root())
            .ok()?
            .iter()
            .map(|part| part.to_str())
            .collect();
        let name = parts?.join("/");
        let (real, inside) = self.folder.resolve(&name).ok()?;
        (inside.as_str() == name).then_some((real, name))
    }

    fn search(&self, action: &Action) -> Result<String> {
        let Query { text } = details(action)?;
        Ok(self.find(&text).report())
    }
}

impl AgentTool for FindCode {
    fn tool(&self) -> Tool {
        Tool::classified("find_code", Class::ReadInside)
    }

    fn description(&self) -> &str {
        "Find a text, in any letter case, in the names and lines of the files of the project. Hidden and ignored files are left out and links are not followed."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {"text": {"type": "string", "minLength": 1}},
            "required": ["text"],
            "additionalProperties": false,
        })
    }

    fn propose(&self, value: Value) -> std::result::Result<Proposal, String> {
        let query: Query = input(value)?;
        if query.text.is_empty() {
            return Err("give a text to find".into());
        }
        Ok(Proposal {
            target: item("top folder", ""),
            content: content(&query),
            preview: None,
        })
    }

    fn run(self: Arc<Self>, _: String, action: Action) -> BoxFuture<'static, Outcome> {
        blocking(move || self.search(&action)).boxed()
    }
}

pub struct ReadCode(Arc<ReadProjectFile>);

impl ReadCode {
    pub fn new(folder: ProjectFolder) -> Self {
        Self(Arc::new(ReadProjectFile(folder)))
    }
}

impl AgentTool for ReadCode {
    fn backs(&self) -> Backs {
        Backs::OneItem
    }

    fn tool(&self) -> Tool {
        Tool::classified("read_code", Class::ReadInside)
    }

    fn description(&self) -> &str {
        "Read a text file of the repository, as it is in the working copy of this task. Long files come in parts."
    }

    fn parameters(&self) -> Value {
        self.0.parameters()
    }

    fn propose(&self, value: Value) -> std::result::Result<Proposal, String> {
        self.0.propose(value)
    }

    fn run(self: Arc<Self>, id: String, action: Action) -> BoxFuture<'static, Outcome> {
        Arc::clone(&self.0).run(id, action)
    }
}

pub struct ChangeCode(pub Writer);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Edited {
    path: String,
    text: Option<String>,
    old: Option<String>,
    #[serde(default)]
    delete: bool,
}

impl AgentTool for ChangeCode {
    fn tool(&self) -> Tool {
        Tool::classified("change_code", Class::Undoable)
    }

    fn description(&self) -> &str {
        "Change a text file of the repository, in the working copy of this task. With \"old\", its only occurrence is replaced by \"text\"; without it, \"text\" is the whole new content. \"delete\" removes the file. The folder must exist. The user sees the change and decides."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "path": {"type": "string", "description": "path inside the repository, with /"},
                "text": {"type": "string"},
                "old": {"type": "string", "description": "the exact text to replace; it must occur once"},
                "delete": {"type": "boolean"},
            },
            "required": ["path"],
            "additionalProperties": false,
        })
    }

    fn propose(&self, value: Value) -> std::result::Result<Proposal, String> {
        let wanted: Edited = input(value)?;
        let (path, before) = self.0.now(&wanted.path)?;
        let after = match (wanted.delete, wanted.text, wanted.old) {
            (true, None, None) if before.is_none() => return Err("there is no such file".into()),
            (true, None, None) => None,
            (false, Some(text), old) => Some(edited(before.as_deref(), old.as_deref(), &text)?),
            _ => return Err("give \"text\", with or without \"old\", or only \"delete\"".into()),
        };
        if after
            .as_ref()
            .is_some_and(|text| text.len() as u64 > MAX_FILE_BYTES)
        {
            return Err("the text is too long".into());
        }
        if before == after {
            return Err("the file already has exactly this content".into());
        }
        Ok(Writer::proposal(path, before, after))
    }

    fn run(self: Arc<Self>, id: String, action: Action) -> BoxFuture<'static, Outcome> {
        self.0.clone().run(id, action)
    }

    fn brings_outside_text(&self) -> bool {
        false
    }
}

fn edited(
    before: Option<&str>,
    old: Option<&str>,
    text: &str,
) -> std::result::Result<String, String> {
    let windows_lines = before.is_some_and(|before| before.contains("\r\n"));
    let in_its_lines = |text: &str| {
        if windows_lines && !text.contains("\r\n") {
            text.replace('\n', "\r\n")
        } else {
            text.to_owned()
        }
    };
    let text = in_its_lines(text);
    let Some(old) = old.map(in_its_lines) else {
        return Ok(text);
    };
    let before = before.ok_or("there is no such file")?;
    if old.is_empty() {
        return Err("\"old\" is empty".into());
    }
    match before.split_once(&old) {
        None => Err("\"old\" does not occur in the file; read the file again".into()),
        Some((_, rest)) if occurs_again(before, &old, rest) => {
            Err("\"old\" occurs more than once; give more of the text around it".into())
        }
        Some((start, end)) => Ok([start, &text, end].concat()),
    }
}

fn occurs_again(before: &str, old: &str, rest: &str) -> bool {
    before.rfind(old) != Some(before.len() - rest.len() - old.len())
}

#[cfg(test)]
mod tests {
    use super::edited;

    #[test]
    fn an_edit_replaces_the_only_occurrence() {
        assert_eq!(edited(Some("a b c"), Some("b"), "x").unwrap(), "a x c");
        assert_eq!(edited(Some("a"), None, "new").unwrap(), "new");
        assert_eq!(edited(None, None, "new").unwrap(), "new");
    }

    #[test]
    fn an_unclear_edit_is_refused() {
        for (before, old) in [
            (Some("a b b"), "b"),
            (Some("aaa"), "aa"),
            (Some("a"), "b"),
            (Some("a"), ""),
            (None, "a"),
        ] {
            assert!(edited(before, Some(old), "x").is_err(), "{before:?} {old}");
        }
    }

    #[test]
    fn an_edit_keeps_the_line_ends_of_the_file() {
        let after = edited(Some("a\r\nb\r\nc\r\n"), Some("a\nb"), "x\ny").unwrap();
        assert_eq!(after, "x\r\ny\r\nc\r\n");
    }
}
