use lumen_verify::format::{Passage, PassageInput};
use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Default, Clone, Copy, Serialize, PartialEq, Eq)]
pub struct Counts {
    pub tool: usize,
    pub system: usize,
    pub context: usize,
    pub user: usize,
    pub passages: usize,
    pub dropped: usize,
}

pub struct Evidence {
    pub passages: Vec<PassageInput>,
    pub question: Option<String>,
    pub counts: Counts,
}

pub fn text(content: &Value) -> String {
    match content {
        Value::String(s) => s.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter_map(|p| p.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

pub fn collect(messages: &[Value]) -> Evidence {
    let mut counts = Counts::default();
    let mut passages = Vec::new();
    let mut question = None;
    for message in messages {
        let role = message
            .get("role")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let body = text(message.get("content").unwrap_or(&Value::Null));
        let kind = match role {
            "tool" | "function" => {
                counts.tool += 1;
                ("tool", counts.tool)
            }
            "system" | "developer" => {
                counts.system += 1;
                ("system", counts.system)
            }
            "user" => {
                counts.user += 1;
                question = Some(body);
                continue;
            }
            _ => continue,
        };
        if body.trim().is_empty() {
            counts.dropped += 1;
            continue;
        }
        let (name, k) = kind;
        passages.push(PassageInput::Passage(Passage {
            id: format!("{name}:{k}.1"),
            text: body,
            source: Some(format!("{name}:{k}")),
            revision: None,
            offset: None,
        }));
    }
    counts.passages = passages.len();
    Evidence {
        passages,
        question,
        counts,
    }
}
