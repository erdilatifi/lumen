use std::sync::Arc;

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
const MAX_SEARCHED_BYTES: u64 = 1024 * 1024;

pub struct FindCode(pub ProjectFolder);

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
    stopped: bool,
}

impl Found {
    fn add(&mut self, hit: String) {
        if self.hits.len() < MAX_HITS {
            self.hits.push(hit);
        } else {
            self.stopped = true;
        }
    }

    fn report(self) -> String {
        let mut text = if self.hits.is_empty() {
            "nothing found".to_owned()
        } else {
            self.hits.join("\n")
        };
        if self.stopped {
            text.push_str("\n[there is more; search for something narrower]");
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
    fn find(&self, wanted: &str) -> Found {
        let wanted = wanted.to_lowercase();
        let mut found = Found::default();
        let walk = WalkBuilder::new(self.0.root())
            .parents(false)
            .git_global(false)
            .git_exclude(false)
            .require_git(false)
            .follow_links(false)
            .sort_by_file_path(std::path::Path::cmp)
            .build();
        for entry in walk.flatten() {
            if found.stopped {
                break;
            }
            if !entry.file_type().is_some_and(|kind| kind.is_file()) {
                continue;
            }
            let Some(name) = self.name(entry.path()) else {
                continue;
            };
            if found.files == MAX_FILES {
                found.stopped = true;
                break;
            }
            found.files += 1;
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
            let Some(text) = read_bytes(entry.path())
                .ok()
                .and_then(|bytes| decode_text(&bytes))
            else {
                continue;
            };
            for (number, line) in text.lines().enumerate() {
                if found.stopped {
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

    fn name(&self, path: &std::path::Path) -> Option<String> {
        let parts: Option<Vec<&str>> = path
            .strip_prefix(self.0.root())
            .ok()?
            .iter()
            .map(|part| part.to_str())
            .collect();
        let name = parts?.join("/");
        let real = self.0.writable(&name).ok()?;
        (real.as_str() == name).then_some(name)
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
        "Find a text, in any letter case, in the names and lines of the files of the project. Hidden and ignored files are left out."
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
