use std::sync::Arc;

use futures::FutureExt;
use futures::future::BoxFuture;
use lumen_actions::{Action, Class, Tool};
use lumen_core::types::LlmPolicy;
use lumen_core::{Error, Result};
use lumen_store::{
    AnswerKind, Conversation, ConversationSearch, LOCAL_WORKSPACE, Message, Part, PartContent,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{
    AgentTool, Outcome, Proposal, Scope, Start, blocking, content, details, input, item, item_id,
};

const MAX_LISTED: usize = 200;

impl Scope {
    fn conversations(&self) -> Result<Vec<Conversation>> {
        let (caller, _) = self.open()?;
        for collection in self.linked()? {
            self.may_read(collection.llm_policy)?;
        }
        let search = ConversationSearch {
            project: Some(self.project.clone()),
            ..ConversationSearch::default()
        };
        let mut found = self.engine.store.conversations(LOCAL_WORKSPACE, &search)?;
        found.retain(|c| caller.owns(&c.created_by));
        Ok(found)
    }

    fn may_read_answer(&self, message: &Message) -> Result<()> {
        let store = &self.engine.store;
        let traces = store.message_traces(LOCAL_WORKSPACE, &message.id)?;
        if traces.is_empty() && message.answer_kind == Some(AnswerKind::Checked) {
            return self.may_read(LlmPolicy::LocalOnly);
        }
        for id in traces {
            let trace = store.trace(&id)?;
            let Some(collection) = trace.and_then(|trace| trace.collection_id) else {
                self.may_read(LlmPolicy::LocalOnly)?;
                continue;
            };
            let policy = store.collection(&collection)?.map(|c| c.llm_policy);
            self.may_read(policy.unwrap_or(LlmPolicy::LocalOnly))?;
        }
        Ok(())
    }
}

pub struct ListConversations(pub Scope);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Nothing {}

impl AgentTool for ListConversations {
    fn tool(&self) -> Tool {
        Tool::classified("list_conversations", Class::ReadInside)
    }

    fn description(&self) -> &str {
        "List the conversations of the project with their ids and titles."
    }

    fn parameters(&self) -> Value {
        json!({"type": "object", "properties": {}, "additionalProperties": false})
    }

    fn propose(&self, value: Value) -> std::result::Result<Proposal, String> {
        let Nothing {} = input(value)?;
        Ok(Proposal {
            target: item("conversations", &self.0.project),
            content: Vec::new(),
            preview: None,
        })
    }

    fn run(self: Arc<Self>, _: String, _: Action) -> BoxFuture<'static, Outcome> {
        blocking(move || {
            let all = self.0.conversations()?;
            let listed: Vec<Value> = all
                .iter()
                .take(MAX_LISTED)
                .map(|c| json!({"conversation": c.id, "title": c.title}))
                .collect();
            Ok(json!({"conversations": listed, "total": all.len()}).to_string())
        })
        .boxed()
    }
}

pub struct ReadConversation(pub Scope);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ConversationInput {
    conversation: String,
    #[serde(default = "super::first_line")]
    from_line: usize,
}

fn names_unsearched(message: &Message) -> bool {
    message.answer_kind.is_none()
        && message
            .parts
            .iter()
            .any(|part| matches!(part, Part::Known(PartContent::Unsearched { .. })))
}

fn written(message: &Message) -> Option<String> {
    if names_unsearched(message) {
        return None;
    }
    let text: Vec<&str> = message
        .parts
        .iter()
        .filter_map(|part| match part {
            Part::Known(PartContent::Text { text }) => Some(text.as_str()),
            _ => None,
        })
        .collect();
    let from = match message.imported {
        true => "from an imported file, written there as ",
        false => "",
    };
    (!text.is_empty()).then(|| format!("{from}{}:\n{}\n", message.role.as_str(), text.join("\n")))
}

impl ReadConversation {
    fn read(&self, action: &Action) -> Result<String> {
        let id = item_id(action)?;
        let start: Start = details(action)?;
        if !self.0.conversations()?.iter().any(|c| c.id == id) {
            return Err(Error::NotFound("this conversation in the project".into()));
        }
        let messages = self.0.engine.store.messages(LOCAL_WORKSPACE, id)?;
        for message in &messages {
            self.0.may_read_answer(message)?;
        }
        let text: Vec<String> = messages.iter().filter_map(written).collect();
        Ok(start.page(&text.join("\n")))
    }
}

impl AgentTool for ReadConversation {
    fn tool(&self) -> Tool {
        Tool::classified("read_conversation", Class::ReadInside)
    }

    fn description(&self) -> &str {
        "Read the text of one conversation of the project by its id. Long ones come in parts."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "conversation": {"type": "string", "description": "an id from list_conversations"},
                "from_line": {"type": "integer", "minimum": 1},
            },
            "required": ["conversation"],
            "additionalProperties": false,
        })
    }

    fn propose(&self, value: Value) -> std::result::Result<Proposal, String> {
        let ConversationInput {
            conversation,
            from_line,
        } = input(value)?;
        Ok(Proposal {
            target: item("conversation", &conversation),
            content: content(&Start { from_line }),
            preview: None,
        })
    }

    fn run(self: Arc<Self>, _: String, action: Action) -> BoxFuture<'static, Outcome> {
        blocking(move || self.read(&action)).boxed()
    }
}
