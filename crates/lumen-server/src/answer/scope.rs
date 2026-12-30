use lumen_core::events::AnswerMode;
use lumen_core::types::{Collection, LlmPolicy};
use lumen_core::{Error, Result};
use lumen_store::{Conversation, LOCAL_WORKSPACE, Project};

use super::AnswerRequest;
use crate::access::Caller;
use crate::engine::Engine;

#[derive(Debug, Clone)]
pub(super) struct ScopeSource {
    pub(super) collection: Collection,
    pub(super) shown_name: String,
}

#[derive(Debug, Clone)]
pub struct AnswerScope {
    pub(super) mode: AnswerMode,
    pub(super) project: Option<Project>,
    pub(super) conversation: Option<Conversation>,
    pub(super) sources: Vec<ScopeSource>,
    pub(super) text_policy: LlmPolicy,
    pub(super) asker: String,
    pub(super) caller: Caller,
}

impl AnswerScope {
    pub(super) fn policy(&self, collection: LlmPolicy) -> LlmPolicy {
        self.text_policy.strictest(collection)
    }

    pub(super) fn automatic(&self) -> bool {
        self.mode == AnswerMode::Auto
    }
}

impl AnswerRequest {
    pub fn is_scoped(&self) -> bool {
        self.conversation_id.is_some()
            || self.project_id.is_some()
            || self.parent_id.is_some()
            || self.mode.is_some()
    }
}

pub(super) fn may_read(run: LlmPolicy, text: LlmPolicy) -> bool {
    run.strictest(text) == run
}

impl Engine {
    pub async fn answer_scope(&self, caller: &Caller, req: &AnswerRequest) -> Result<AnswerScope> {
        let conversation = match &req.conversation_id {
            Some(id) => Some(self.writable_conversation(caller, id)?),
            None if req.parent_id.is_some() => {
                return Err(Error::Invalid(
                    "`parent_id` needs the `conversation_id` it belongs to".into(),
                ));
            }
            None => None,
        };
        let project_id = match (&req.project_id, &conversation) {
            (Some(id), Some(c)) if *id != c.project_id => {
                return Err(Error::Invalid(
                    "the conversation belongs to another project".into(),
                ));
            }
            (Some(id), _) => Some(id.clone()),
            (None, c) => c.as_ref().map(|c| c.project_id.clone()),
        };
        let project = match project_id {
            Some(id) => {
                let project = self.readable_project(caller, &id)?;
                Some(self.store.active_project(LOCAL_WORKSPACE, &project.id)?)
            }
            None => None,
        };
        let mode = req.mode.unwrap_or_default();
        let named = req.retrieve.collection.trim();
        let mut sources = match &project {
            Some(p) => self
                .store
                .project_collections(LOCAL_WORKSPACE, &p.id)?
                .into_iter()
                .filter(|linked| caller.can_read(&linked.collection))
                .map(|linked| ScopeSource {
                    collection: linked.collection,
                    shown_name: linked.display_name,
                })
                .collect(),
            None if named.is_empty() && mode == AnswerMode::Chat => Vec::new(),
            None => {
                let collection = self.readable(caller, named)?;
                vec![ScopeSource {
                    shown_name: collection.name.clone(),
                    collection,
                }]
            }
        };
        if project.is_some() && !named.is_empty() {
            sources.retain(|s| s.collection.id == named || s.collection.name == named);
            if sources.is_empty() {
                return Err(Error::NotFound(format!("collection '{named}'")));
            }
        }
        let text_policy = match (&project, sources.first()) {
            (Some(p), _) => p.llm_policy,
            (None, Some(s)) => s.collection.llm_policy,
            (None, None) => LlmPolicy::LocalOnly,
        };
        match &req.retrieve.index_id {
            Some(id) if mode != AnswerMode::Chat => {
                let index = self.store.index(id)?;
                sources.retain(|s| {
                    index
                        .as_ref()
                        .is_some_and(|i| i.collection_id == s.collection.id)
                });
                if sources.is_empty() {
                    return Err(Error::NotFound(format!("index '{id}'")));
                }
            }
            _ => sources.retain(|s| s.collection.default_index_id.is_some()),
        }
        let scope = AnswerScope {
            mode,
            project,
            conversation,
            sources,
            text_policy,
            asker: caller.principal(),
            caller: caller.clone(),
        };
        self.require_scoped_model(&scope, req).await?;
        Ok(scope)
    }

    async fn require_scoped_model(&self, scope: &AnswerScope, req: &AnswerRequest) -> Result<()> {
        let chat = scope.mode == AnswerMode::Chat;
        let allowed = match chat || scope.sources.is_empty() {
            true => self.llm.generation_allowed(scope.text_policy),
            false => scope.sources.iter().any(|s| {
                self.llm
                    .generation_allowed(scope.policy(s.collection.llm_policy))
            }),
        };
        if allowed {
            let provider = match &req.provider {
                Some(name) => name.clone(),
                None => self.effective_pipeline(&req.retrieve)?.generation.provider,
            };
            return self.llm.require_connected(&provider).await;
        }
        match &req.provider {
            Some(name) => Err(Error::Policy(format!(
                "provider '{name}' was requested, but no LLM may read this project"
            ))),
            None if chat => Err(Error::Policy(
                "no LLM may read this project, so it has no chat".into(),
            )),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_reads_only_text_that_is_no_stricter_than_itself() {
        use LlmPolicy::{AskEachTime, LocalOnly, NoLlm, RemoteAllowed};
        let loose_to_strict = [RemoteAllowed, AskEachTime, LocalOnly, NoLlm];
        for (run_at, run) in loose_to_strict.into_iter().enumerate() {
            for (text_at, text) in loose_to_strict.into_iter().enumerate() {
                assert_eq!(may_read(run, text), run_at >= text_at, "{run:?} {text:?}");
            }
        }
    }
}
