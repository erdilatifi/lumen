use std::borrow::Cow;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::client::Message;
use crate::wire::ProviderKind;

pub(crate) const MADE_ID: &str = "lumen-";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Content {
    Text(String),
    Parts(Vec<Part>),
}

impl Content {
    pub fn text(&self) -> Cow<'_, str> {
        match self {
            Self::Text(text) => Cow::Borrowed(text),
            Self::Parts(parts) => Cow::Owned(
                parts
                    .iter()
                    .filter_map(|part| match part {
                        Part::Text { text } => Some(text.as_str()),
                        _ => None,
                    })
                    .collect(),
            ),
        }
    }

    pub(crate) fn parts(&self) -> &[Part] {
        match self {
            Self::Text(_) => &[],
            Self::Parts(parts) => parts,
        }
    }
}

impl From<String> for Content {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

impl From<&str> for Content {
    fn from(text: &str) -> Self {
        Self::Text(text.into())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Part {
    Text {
        text: String,
    },
    Image {
        media_type: String,
        data: String,
    },
    ToolCall(ToolCall),
    ToolResult(ToolResult),
    Sealed {
        provider: ProviderKind,
        block: Value,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: String,
    pub seal: Option<String>,
}

impl ToolCall {
    pub fn input(&self) -> Option<Value> {
        if self.arguments.trim().is_empty() {
            return Some(Value::Object(Map::new()));
        }
        serde_json::from_str(&self.arguments)
            .ok()
            .filter(Value::is_object)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolResult {
    pub call_id: String,
    pub name: String,
    pub content: String,
    pub is_error: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolDef {
    pub name: String,
    pub description: String,
    pub parameters: Value,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub enum ToolChoice {
    #[default]
    Auto,
    None,
    Required,
    Named(String),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Tools {
    pub defs: Vec<ToolDef>,
    pub choice: ToolChoice,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Usage {
    pub input: Option<u64>,
    pub output: Option<u64>,
    pub cache_write: bool,
}

#[derive(Debug, Clone)]
pub enum TurnEvent {
    Text(String),
    Unseen(usize),
    Done(Turn),
}

#[derive(Debug, Clone)]
pub struct Turn {
    pub message: Message,
    pub usage: Usage,
}

impl Turn {
    pub fn calls(&self) -> impl Iterator<Item = &ToolCall> {
        self.message
            .content
            .parts()
            .iter()
            .filter_map(|part| match part {
                Part::ToolCall(call) => Some(call),
                _ => None,
            })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn call(arguments: &str) -> ToolCall {
        ToolCall {
            id: "c".into(),
            name: "read_file".into(),
            arguments: arguments.into(),
            seal: None,
        }
    }

    #[test]
    fn text_content_serializes_as_a_plain_string() {
        assert_eq!(
            serde_json::to_string(&Message::user("q")).unwrap(),
            r#"{"role":"user","content":"q"}"#
        );
        let message: Message = serde_json::from_str(r#"{"role":"user","content":"q"}"#).unwrap();
        assert_eq!(message.content, Content::from("q"));
    }

    #[test]
    fn parts_join_their_text_only() {
        let content = Content::Parts(vec![
            Part::Text { text: "a".into() },
            Part::ToolCall(call("{}")),
            Part::Text { text: "b".into() },
        ]);
        assert_eq!(content.text(), "ab");
    }

    #[test]
    fn only_a_json_object_is_an_input() {
        assert_eq!(call("").input(), Some(json!({})));
        assert_eq!(
            call(r#"{"path":"a.md"}"#).input(),
            Some(json!({"path": "a.md"}))
        );
        for broken in [r#"{"path":"#, "[1]", "7"] {
            assert_eq!(call(broken).input(), None, "{broken}");
        }
    }
}
