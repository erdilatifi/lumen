mod code;
mod command;
mod conversations;
mod files;
mod skills;
mod sources;
mod web;
mod write;

#[cfg(test)]
mod tests;

use std::sync::Arc;

use lumen_actions::{Action, Target};
use lumen_core::types::{Collection, LlmPolicy};
use lumen_core::{Error, Result};
use lumen_store::{LOCAL_WORKSPACE, Project};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[cfg(test)]
pub(super) use tests::link_folder;

use super::{AgentTool, Backs, Outcome, Proposal};
use crate::access::Caller;
use crate::engine::Engine;

pub use code::{ChangeCode, FindCode, ReadCode};
pub use command::RunCommand;
pub use conversations::{ListConversations, ReadConversation};
pub(super) use files::read_bytes;
pub use files::{ListProjectFolder, Names, ProjectFolder, ReadProjectFile};
pub use skills::ReadSkill;
pub use sources::{ReadSource, SearchSources};
pub use web::OpenWebPage;
pub use write::Writer;

const PAGE_BYTES: usize = 40 * 1024;

#[derive(Clone)]
pub struct Scope {
    pub engine: Arc<Engine>,
    pub caller: Caller,
    pub project: String,
    pub run_policy: LlmPolicy,
}

impl Scope {
    pub async fn tools(&self) -> Vec<Arc<dyn AgentTool>> {
        let mut tools: Vec<Arc<dyn AgentTool>> = vec![
            Arc::new(SearchSources(self.clone())),
            Arc::new(ReadSource(self.clone())),
            Arc::new(ListConversations(self.clone())),
            Arc::new(ReadConversation(self.clone())),
        ];
        let scope = self.clone();
        if let Ok(Some(skill)) =
            tokio::task::spawn_blocking(move || ReadSkill::offered(&scope)).await
        {
            tools.push(Arc::new(skill));
        }
        tools
    }

    fn open(&self) -> Result<(Caller, Project)> {
        let caller = self
            .engine
            .current(&self.caller)
            .ok_or_else(|| Error::Forbidden("this key is no longer valid".into()))?;
        let project = self.engine.readable_project(&caller, &self.project)?;
        self.may_read(project.llm_policy)?;
        Ok((caller, project))
    }

    fn may_read(&self, policy: LlmPolicy) -> Result<()> {
        if may_reach(policy, self.run_policy) {
            Ok(())
        } else {
            Err(Error::Policy(
                "the model of this task may not read this text".into(),
            ))
        }
    }

    fn linked(&self) -> Result<Vec<Collection>> {
        let linked = self
            .engine
            .store
            .project_collections(LOCAL_WORKSPACE, &self.project)?;
        Ok(linked.into_iter().map(|link| link.collection).collect())
    }

    fn collections(&self) -> Result<Vec<Collection>> {
        let (caller, _) = self.open()?;
        let mut linked = self.linked()?;
        linked.retain(|c| caller.can_read(c) && may_reach(c.llm_policy, self.run_policy));
        Ok(linked)
    }
}

fn may_reach(text: LlmPolicy, run: LlmPolicy) -> bool {
    match (text, run) {
        (LlmPolicy::NoLlm, _) | (_, LlmPolicy::NoLlm) => false,
        (LlmPolicy::LocalOnly | LlmPolicy::AskEachTime, run) => run == LlmPolicy::LocalOnly,
        (LlmPolicy::RemoteAllowed, _) => true,
    }
}

fn input<T: DeserializeOwned>(value: Value) -> std::result::Result<T, String> {
    serde_json::from_value(value).map_err(|error| error.to_string())
}

fn content<T: Serialize>(value: &T) -> Vec<u8> {
    json!(value).to_string().into_bytes()
}

fn details<T: DeserializeOwned>(action: &Action) -> Result<T> {
    serde_json::from_slice(action.content()).map_err(|error| Error::Invalid(error.to_string()))
}

fn item(kind: &str, id: &str) -> Target {
    Target::ProjectItem {
        kind: kind.into(),
        id: id.into(),
    }
}

fn item_id(action: &Action) -> Result<&str> {
    match action.target() {
        Target::ProjectItem { id, .. } => Ok(id),
        other => Err(Error::Invalid(format!("{other} is not a thing to read"))),
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct Start {
    #[serde(default = "first_line")]
    from_line: usize,
}

fn first_line() -> usize {
    1
}

impl Start {
    fn page(self, text: &str) -> String {
        let total = text.lines().count();
        let from = self.from_line.max(1);
        let mut page = String::new();
        let mut next = from;
        for line in text.lines().skip(from - 1) {
            if page.len() + line.len() >= PAGE_BYTES {
                if page.is_empty() {
                    page.push_str(&line[..line.floor_char_boundary(PAGE_BYTES)]);
                    page.push_str("\n[this line is longer and was cut]\n");
                    next += 1;
                }
                break;
            }
            page.push_str(line);
            page.push('\n');
            next += 1;
        }
        if next <= total {
            page.push_str(&format!(
                "\n[lines {from} to {} of {total}; go on with from_line {next}]",
                next - 1
            ));
        } else if from > total && total > 0 {
            page = format!("[there are only {total} lines]");
        }
        page
    }
}

async fn blocking(work: impl FnOnce() -> Result<String> + Send + 'static) -> Outcome {
    match tokio::task::spawn_blocking(work).await {
        Ok(read) => outcome(read),
        Err(_) => Outcome::Failed("the tool broke off".into()),
    }
}

fn outcome(read: Result<String>) -> Outcome {
    match read {
        Ok(text) => Outcome::Done(text),
        Err(error) => Outcome::Failed(error.to_string()),
    }
}
