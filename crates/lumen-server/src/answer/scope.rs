use lumen_core::events::AnswerMode;
use lumen_core::types::{Collection, LlmPolicy};
use lumen_core::{Error, Result};
use lumen_store::{Conversation, LOCAL_WORKSPACE, Project};

use super::AnswerRequest;
use crate::access::Caller;
use crate::engine::Engine;

#[derive(Debug, Clone)]
pub struct AnswerScope {
    pub(super) mode: AnswerMode,
    pub(super) project: Option<Project>,
    pub(super) conversation: Option<Conversation>,
    pub(super) sources: Vec<Collection>,
    pub(super) text_policy: LlmPolicy,
    pub(super) asker: String,
}

impl AnswerScope {
    pub(super) fn policy(&self, collection: LlmPolicy) -> LlmPolicy {
        strictest(self.text_policy, collection)
    }

    pub(super) fn automatic(&self) -> bool {
        self.mode == AnswerMode::Auto
    }
}

impl AnswerRequest {
    pub fn is_scoped(&self) -> bool {
        self.conversation_id.is_some() || self.project_id.is_some() || self.mode.is_some()
    }
}

fn strictness(policy: LlmPolicy) -> u8 {
    match policy {
        LlmPolicy::RemoteAllowed => 0,
        LlmPolicy::LocalOnly => 1,
        LlmPolicy::NoLlm => 2,
    }
}

pub(super) fn strictest(a: LlmPolicy, b: LlmPolicy) -> LlmPolicy {
    if strictness(a) >= strictness(b) { a } else { b }
}

pub(super) fn may_read(run: LlmPolicy, text: LlmPolicy) -> bool {
    strictness(run) >= strictness(text)
}

fn owned(caller: &Caller, created_by: &str) -> bool {
    caller.sees_everything() || caller.principal() == created_by
}

impl Engine {
    pub async fn answer_scope(&self, caller: &Caller, req: &AnswerRequest) -> Result<AnswerScope> {
        let conversation = match &req.conversation_id {
            Some(id) => Some(
                self.store
                    .conversation(LOCAL_WORKSPACE, id)?
                    .filter(|c| owned(caller, &c.created_by))
                    .ok_or_else(|| Error::NotFound(format!("conversation '{id}'")))?,
            ),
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
            Some(id) => Some(
                self.store
                    .project(LOCAL_WORKSPACE, &id)?
                    .filter(|p| owned(caller, &p.created_by))
                    .ok_or_else(|| Error::NotFound(format!("project '{id}'")))?,
            ),
            None => None,
        };
        let mode = req.mode.unwrap_or_default();
        let named = req.retrieve.collection.trim();
        let mut sources = match &project {
            Some(p) => self
                .store
                .project_collections(LOCAL_WORKSPACE, &p.id)?
                .into_iter()
                .map(|linked| linked.collection)
                .filter(|c| caller.can_read(c))
                .collect(),
            None if named.is_empty() && mode == AnswerMode::Chat => Vec::new(),
            None => vec![self.readable(caller, named)?],
        };
        if project.is_some() && !named.is_empty() {
            sources.retain(|c| c.id == named || c.name == named);
            if sources.is_empty() {
                return Err(Error::NotFound(format!("collection '{named}'")));
            }
        }
        let text_policy = match (&project, sources.first()) {
            (Some(p), _) => p.llm_policy,
            (None, Some(c)) => c.llm_policy,
            (None, None) => LlmPolicy::LocalOnly,
        };
        sources.retain(|c| c.default_index_id.is_some() || req.retrieve.index_id.is_some());
        let scope = AnswerScope {
            mode,
            project,
            conversation,
            sources,
            text_policy,
            asker: caller.principal(),
        };
        self.require_scoped_model(&scope, req).await?;
        Ok(scope)
    }

    async fn require_scoped_model(&self, scope: &AnswerScope, req: &AnswerRequest) -> Result<()> {
        let chat = scope.mode == AnswerMode::Chat;
        let allowed = match chat || scope.sources.is_empty() {
            true => self.llm.generation_allowed(scope.text_policy),
            false => scope
                .sources
                .iter()
                .any(|c| self.llm.generation_allowed(scope.policy(c.llm_policy))),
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
