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

use super::files::read_bytes;
use super::{AgentTool, Outcome, ProjectFolder, Proposal, blocking, content, details, input, item};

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
