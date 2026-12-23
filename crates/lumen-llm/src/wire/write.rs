use lumen_core::{Error, Result};
use serde_json::{Map, Value, json};

use crate::client::{ChatRequest, Message};
use crate::content::{Content, MADE_ID, Part, ToolCall, ToolChoice, ToolDef, ToolResult, Tools};
use crate::wire::ProviderKind;

pub(super) fn openai(messages: &[Message]) -> Vec<Value> {
    messages.iter().flat_map(openai_message).collect()
}

fn openai_message(message: &Message) -> Vec<Value> {
    let Content::Parts(parts) = &message.content else {
        return vec![plain(message)];
    };
    let mut out: Vec<Value> = results(parts)
        .map(|r| json!({"role": "tool", "tool_call_id": r.call_id, "content": r.content}))
        .collect();
    let calls: Vec<Value> = calls(parts)
        .map(|c| {
            let arguments = if c.arguments.trim().is_empty() {
                "{}"
            } else {
                &c.arguments
            };
            json!({
                "id": c.id,
                "type": "function",
                "function": {"name": c.name, "arguments": arguments},
            })
        })
        .collect();
    let content = if parts.iter().any(|p| matches!(p, Part::Image { .. })) {
        parts.iter().filter_map(openai_part).collect()
    } else {
        let text = message.content.text();
        if text.is_empty() {
            Value::Null
        } else {
            json!(text)
        }
    };
    if !out.is_empty() && calls.is_empty() && content.is_null() {
        return out;
    }
    let role = if out.is_empty() {
        message.role.as_str()
    } else {
        "user"
    };
    let content = if content.is_null() && calls.is_empty() {
        json!("")
    } else {
        content
    };
    let mut rest = json!({"role": role, "content": content});
    if !calls.is_empty() {
        rest["tool_calls"] = Value::Array(calls);
    }
    out.push(rest);
    out
}

fn openai_part(part: &Part) -> Option<Value> {
    match part {
        Part::Text { text } => Some(json!({"type": "text", "text": text})),
        Part::Image { media_type, data } => Some(json!({
            "type": "image_url",
            "image_url": {"url": format!("data:{media_type};base64,{data}")},
        })),
        _ => None,
    }
}

pub(super) fn anthropic(turns: &[&Message]) -> Vec<Value> {
    let role = |role: &str| match role {
        "assistant" => "assistant",
        _ => "user",
    };
    grouped(turns, role)
        .into_iter()
        .map(|(role, group)| match group.as_slice() {
            [
                Message {
                    content: Content::Text(text),
                    ..
                },
            ] => json!({"role": role, "content": text}),
            _ => json!({"role": role, "content": blocks(&group, anthropic_part)}),
        })
        .collect()
}

fn anthropic_part(part: &Part) -> Option<Value> {
    match part {
        Part::Text { text } => (!text.is_empty()).then(|| json!({"type": "text", "text": text})),
        Part::Image { media_type, data } => Some(json!({
            "type": "image",
            "source": {"type": "base64", "media_type": media_type, "data": data},
        })),
        Part::ToolCall(call) => Some(json!({
            "type": "tool_use",
            "id": call.id,
            "name": call.name,
            "input": object(call),
        })),
        Part::ToolResult(result) => Some(json!({
            "type": "tool_result",
            "tool_use_id": result.call_id,
            "content": result.content,
            "is_error": result.is_error,
        })),
        Part::Sealed { provider, block } => {
            (*provider == ProviderKind::Anthropic).then(|| block.clone())
        }
    }
}

pub(super) fn gemini(turns: &[&Message]) -> Vec<Value> {
    let role = |role: &str| match role {
        "assistant" => "model",
        _ => "user",
    };
    grouped(turns, role)
        .into_iter()
        .map(|(role, group)| json!({"role": role, "parts": blocks(&group, gemini_part)}))
        .collect()
}

fn gemini_part(part: &Part) -> Option<Value> {
    match part {
        Part::Text { text } => Some(json!({"text": text})),
        Part::Image { media_type, data } => {
            Some(json!({"inlineData": {"mimeType": media_type, "data": data}}))
        }
        Part::ToolCall(call) => {
            let mut function = json!({"name": call.name, "args": object(call)});
            add_given_id(&mut function, "id", &call.id);
            let mut part = json!({"functionCall": function});
            if let Some(seal) = &call.seal {
                part["thoughtSignature"] = json!(seal);
            }
            Some(part)
        }
        Part::ToolResult(result) => {
            let key = if result.is_error { "error" } else { "output" };
            let mut function =
                json!({"name": result.name, "response": {key: result.content.as_str()}});
            add_given_id(&mut function, "id", &result.call_id);
            Some(json!({"functionResponse": function}))
        }
        Part::Sealed { provider, block } => {
            (*provider == ProviderKind::Gemini).then(|| block.clone())
        }
    }
}

pub(super) fn ollama(messages: &[Message]) -> Vec<Value> {
    messages.iter().flat_map(ollama_message).collect()
}

fn ollama_message(message: &Message) -> Vec<Value> {
    let Content::Parts(parts) = &message.content else {
        return vec![plain(message)];
    };
    let mut out: Vec<Value> = results(parts)
        .map(|r| {
            let mut result = json!({"role": "tool", "tool_name": r.name, "content": r.content});
            add_given_id(&mut result, "tool_call_id", &r.call_id);
            result
        })
        .collect();
    let calls: Vec<Value> = calls(parts)
        .map(|c| {
            let mut call = json!({"function": {"name": c.name, "arguments": object(c)}});
            add_given_id(&mut call, "id", &c.id);
            call
        })
        .collect();
    let images: Vec<&str> = parts
        .iter()
        .filter_map(|p| match p {
            Part::Image { data, .. } => Some(data.as_str()),
            _ => None,
        })
        .collect();
    let text = message.content.text();
    if !out.is_empty() && calls.is_empty() && images.is_empty() && text.is_empty() {
        return out;
    }
    let role = if out.is_empty() {
        message.role.as_str()
    } else {
        "user"
    };
    let mut rest = json!({"role": role, "content": text});
    if !images.is_empty() {
        rest["images"] = json!(images);
    }
    if !calls.is_empty() {
        rest["tool_calls"] = Value::Array(calls);
    }
    out.push(rest);
    out
}

fn plain(message: &Message) -> Value {
    json!({"role": message.role, "content": message.content.text()})
}

fn results(parts: &[Part]) -> impl Iterator<Item = &ToolResult> {
    parts.iter().filter_map(|part| match part {
        Part::ToolResult(result) => Some(result),
        _ => None,
    })
}

fn calls(parts: &[Part]) -> impl Iterator<Item = &ToolCall> {
    parts.iter().filter_map(|part| match part {
        Part::ToolCall(call) => Some(call),
        _ => None,
    })
}

fn object(call: &ToolCall) -> Value {
    call.input().unwrap_or_else(|| Value::Object(Map::new()))
}

fn add_given_id(target: &mut Value, key: &str, id: &str) {
    if !id.starts_with(MADE_ID) {
        target[key] = json!(id);
    }
}

fn has_results(message: &Message) -> bool {
    results(message.content.parts()).next().is_some()
}

fn grouped<'a>(
    turns: &[&'a Message],
    role_of: fn(&str) -> &'static str,
) -> Vec<(&'static str, Vec<&'a Message>)> {
    let mut groups: Vec<(&'static str, Vec<&Message>)> = Vec::new();
    for &message in turns {
        let role = role_of(&message.role);
        match groups.last_mut() {
            Some((last, group))
                if role == "user"
                    && *last == role
                    && (has_results(message) || group.iter().any(|m| has_results(m))) =>
            {
                group.push(message);
            }
            _ => groups.push((role, vec![message])),
        }
    }
    groups
}

fn blocks(group: &[&Message], write: fn(&Part) -> Option<Value>) -> Vec<Value> {
    let parts: Vec<Part> = group
        .iter()
        .flat_map(|message| match &message.content {
            Content::Text(text) => vec![Part::Text { text: text.clone() }],
            Content::Parts(parts) => parts.clone(),
        })
        .collect();
    let (results, rest): (Vec<&Part>, Vec<&Part>) = parts
        .iter()
        .partition(|part| matches!(part, Part::ToolResult(_)));
    results.into_iter().chain(rest).filter_map(write).collect()
}

pub(super) fn add_tools(kind: ProviderKind, body: &mut Value, tools: &Tools) -> Result<()> {
    if tools.defs.is_empty() {
        return Ok(());
    }
    match kind {
        ProviderKind::Openai | ProviderKind::Azure => {
            body["tools"] = tools.defs.iter().map(function_tool).collect();
            body["tool_choice"] = match &tools.choice {
                ToolChoice::Auto => json!("auto"),
                ToolChoice::None => json!("none"),
                ToolChoice::Required => json!("required"),
                ToolChoice::Named(name) => {
                    json!({"type": "function", "function": {"name": name}})
                }
            };
        }
        ProviderKind::Anthropic => {
            body["tools"] = tools
                .defs
                .iter()
                .map(|t| {
                    json!({
                        "name": t.name,
                        "description": t.description,
                        "input_schema": t.parameters,
                    })
                })
                .collect();
            body["tool_choice"] = match &tools.choice {
                ToolChoice::Auto => json!({"type": "auto"}),
                ToolChoice::None => json!({"type": "none"}),
                ToolChoice::Required => json!({"type": "any"}),
                ToolChoice::Named(name) => json!({"type": "tool", "name": name}),
            };
        }
        ProviderKind::Gemini => {
            let declarations: Vec<Value> = tools
                .defs
                .iter()
                .map(|t| {
                    json!({
                        "name": t.name,
                        "description": t.description,
                        "parametersJsonSchema": t.parameters,
                    })
                })
                .collect();
            body["tools"] = json!([{"functionDeclarations": declarations}]);
            body["toolConfig"] = json!({"functionCallingConfig": match &tools.choice {
                ToolChoice::Auto => json!({"mode": "AUTO"}),
                ToolChoice::None => json!({"mode": "NONE"}),
                ToolChoice::Required => json!({"mode": "ANY"}),
                ToolChoice::Named(name) => {
                    json!({"mode": "ANY", "allowedFunctionNames": [name]})
                }
            }});
        }
        ProviderKind::Ollama => match tools.choice {
            ToolChoice::Auto => body["tools"] = tools.defs.iter().map(function_tool).collect(),
            ToolChoice::None => {}
            ToolChoice::Required | ToolChoice::Named(_) => {
                return Err(Error::Invalid("Ollama cannot force a tool call".into()));
            }
        },
    }
    Ok(())
}

fn function_tool(tool: &ToolDef) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": tool.name,
            "description": tool.description,
            "parameters": tool.parameters,
        },
    })
}

pub(super) fn images_come_from_users(request: &ChatRequest) -> Result<()> {
    let misplaced = request.messages.iter().any(|message| {
        message.role != "user"
            && message
                .content
                .parts()
                .iter()
                .any(|p| matches!(p, Part::Image { .. }))
    });
    if misplaced {
        return Err(Error::Invalid("only user messages may carry images".into()));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
