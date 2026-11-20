use reqwest::RequestBuilder;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::client::{ChatRequest, Message, ProviderConfig};

const ANTHROPIC_VERSION: &str = "2026-10-21";
const AZURE_API_VERSION: &str = "2024-10-21";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProviderKind {
    #[default]
    Openai,
    Anthropic,
    Gemini,
    Ollama,
    Azure,
}

#[derive(Debug, PartialEq)]
pub enum StreamLine {
    Delta(String),
    Done,
    Fail(String),
    Skip,
}

impl ProviderKind {
    pub fn url(self, config: &ProviderConfig, model: &str) -> String {
        let base = config.base_url.trim_end_matches('/');
        match self {
            Self::Openai => format!("{base}/chat/completions"),
            Self::Anthropic => format!("{base}/messages"),
            Self::Gemini => format!("{base}/models/{model}:streamGenerateContent?alt=sse"),
            Self::Ollama => format!("{base}/api/chat"),
            Self::Azure => format!(
                "{base}/openai/deployments/{model}/chat/completions?api-version={}",
                config.api_version.as_deref().unwrap_or(AZURE_API_VERSION)
            ),
        }
    }

    pub fn authorize(self, request: RequestBuilder, key: Option<&str>) -> RequestBuilder {
        let request = match self {
            Self::Anthropic => request.header("anthropic-version", ANTHROPIC_VERSION),
            _ => request,
        };
        let Some(key) = key else {
            return request;
        };
        match self {
            Self::Openai | Self::Ollama => request.bearer_auth(key),
            Self::Anthropic => request.header("x-api-key", key),
            Self::Gemini => request.header("x-goog-api-key", key),
            Self::Azure => request.header("api-key", key),
        }
    }

    pub fn body(self, model: &str, request: &ChatRequest) -> Value {
        match self {
            Self::Openai | Self::Azure => json!({
                "model": model,
                "messages": request.messages,
                "max_tokens": request.max_tokens,
                "temperature": request.temperature,
                "stream": true,
            }),
            Self::Anthropic => {
                let (system, turns) = split_system(&request.messages);
                let mut body = json!({
                    "model": model,
                    "max_tokens": request.max_tokens,
                    "messages": turns,
                    "stream": true,
                });
                if !system.is_empty() {
                    body["system"] = json!(system);
                }
                body
            }
            Self::Gemini => {
                let (system, turns) = split_system(&request.messages);
                let contents: Vec<Value> = turns
                    .iter()
                    .map(|m| {
                        let role = if m.role == "assistant" {
                            "model"
                        } else {
                            "user"
                        };
                        json!({"role": role, "parts": [{"text": m.content}]})
                    })
                    .collect();
                let mut body = json!({
                    "contents": contents,
                    "generationConfig": {
                        "maxOutputTokens": request.max_tokens,
                        "temperature": request.temperature,
                    },
                });
                if !system.is_empty() {
                    body["systemInstruction"] = json!({"parts": [{"text": system}]});
                }
                body
            }
            Self::Ollama => json!({
                "model": model,
                "messages": request.messages,
                "stream": true,
                "options": {
                    "temperature": request.temperature,
                    "num_predict": request.max_tokens,
                },
            }),
        }
    }

    pub fn parse(self, line: &str) -> StreamLine {
        let line = line.trim();
        let data = match self {
            Self::Ollama => line,
            _ => match line.strip_prefix("data:") {
                Some(data) => data.trim(),
                None => return StreamLine::Skip,
            },
        };
        if data == "[DONE]" {
            return StreamLine::Done;
        }
        let Ok(value) = serde_json::from_str::<Value>(data) else {
            return StreamLine::Skip;
        };
        if let Some(error) = value.get("error").filter(|e| !e.is_null()) {
            return StreamLine::Fail(error_message(error));
        }
        let text = match self {
            Self::Openai | Self::Azure => value["choices"][0]["delta"]["content"]
                .as_str()
                .map(String::from),
            Self::Anthropic if value["type"] == "message_stop" => return StreamLine::Done,
            Self::Anthropic => (value["delta"]["type"] == "text_delta")
                .then(|| value["delta"]["text"].as_str().map(String::from))
                .flatten(),
            Self::Gemini => value["candidates"][0]["content"]["parts"]
                .as_array()
                .map(|parts| parts.iter().filter_map(|p| p["text"].as_str()).collect()),
            Self::Ollama => value["message"]["content"].as_str().map(String::from),
        };
        match text {
            Some(text) if !text.is_empty() => StreamLine::Delta(text),
            _ if self == Self::Ollama && value["done"] == true => StreamLine::Done,
            _ => StreamLine::Skip,
        }
    }
}

fn split_system(messages: &[Message]) -> (String, Vec<&Message>) {
    let (system, turns): (Vec<&Message>, Vec<&Message>) =
        messages.iter().partition(|m| m.role == "system");
    let system = system
        .iter()
        .map(|m| m.content.as_str())
        .collect::<Vec<_>>()
        .join("\n\n");
    (system, turns)
}

fn error_message(error: &Value) -> String {
    error["message"]
        .as_str()
        .or_else(|| error.as_str())
        .map(String::from)
        .unwrap_or_else(|| error.to_string())
}

pub fn parse_sse_line(line: &str) -> StreamLine {
    ProviderKind::Openai.parse(line)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> ChatRequest {
        ChatRequest {
            messages: vec![
                Message::system("cite"),
                Message::user("q"),
                Message {
                    role: "assistant".into(),
                    content: "a".into(),
                },
            ],
            model: None,
            max_tokens: 64,
            temperature: 0.2,
        }
    }

    fn config(base_url: &str) -> ProviderConfig {
        serde_json::from_value(json!({"name": "p", "base_url": base_url, "model": "m"})).unwrap()
    }

    #[test]
    fn parses_openai_chunks() {
        assert_eq!(
            parse_sse_line(r#"data: {"choices":[{"delta":{"content":"Hi"}}]}"#),
            StreamLine::Delta("Hi".into())
        );
        assert_eq!(parse_sse_line("data: [DONE]"), StreamLine::Done);
        assert_eq!(parse_sse_line(": keep-alive"), StreamLine::Skip);
        assert_eq!(
            parse_sse_line(r#"data: {"choices":[{"delta":{"role":"assistant"}}]}"#),
            StreamLine::Skip
        );
        assert_eq!(
            parse_sse_line(r#"data: {"error":{"message":"rate limited"}}"#),
            StreamLine::Fail("rate limited".into())
        );
    }

    #[test]
    fn kind_defaults_to_openai_and_reads_lowercase_names() {
        assert_eq!(config("http://x").kind, ProviderKind::Openai);
        for (name, kind) in [
            ("anthropic", ProviderKind::Anthropic),
            ("gemini", ProviderKind::Gemini),
            ("ollama", ProviderKind::Ollama),
            ("azure", ProviderKind::Azure),
        ] {
            let parsed: ProviderConfig = serde_json::from_value(
                json!({"name": "p", "base_url": "http://x", "model": "m", "kind": name}),
            )
            .unwrap();
            assert_eq!(parsed.kind, kind);
        }
    }

    #[test]
    fn builds_each_endpoint() {
        let mut c = config("https://host/v1/");
        assert_eq!(
            ProviderKind::Anthropic.url(&c, "m"),
            "https://host/v1/messages"
        );
        assert_eq!(
            ProviderKind::Gemini.url(&c, "g"),
            "https://host/v1/models/g:streamGenerateContent?alt=sse"
        );
        assert_eq!(
            ProviderKind::Ollama.url(&c, "m"),
            "https://host/v1/api/chat"
        );
        assert_eq!(
            ProviderKind::Azure.url(&c, "dep"),
            "https://host/v1/openai/deployments/dep/chat/completions?api-version=2024-10-21"
        );
        c.api_version = Some("2025-01-01".into());
        assert!(
            ProviderKind::Azure
                .url(&c, "dep")
                .ends_with("api-version=2025-01-01")
        );
    }

    #[test]
    fn anthropic_lifts_the_system_prompt_and_sends_no_temperature() {
        let body = ProviderKind::Anthropic.body("m", &request());
        assert_eq!(body["system"], "cite");
        assert_eq!(body["messages"].as_array().unwrap().len(), 2);
        assert_eq!(body["messages"][0]["role"], "user");
        assert!(body.get("temperature").is_none());
        assert_eq!(body["max_tokens"], 64);
    }

    #[test]
    fn gemini_maps_roles_and_generation_settings() {
        let body = ProviderKind::Gemini.body("m", &request());
        assert_eq!(body["systemInstruction"]["parts"][0]["text"], "cite");
        assert_eq!(body["contents"][0]["role"], "user");
        assert_eq!(body["contents"][1]["role"], "model");
        assert_eq!(body["generationConfig"]["maxOutputTokens"], 64);
    }

    #[test]
    fn ollama_puts_limits_in_options() {
        let body = ProviderKind::Ollama.body("m", &request());
        assert_eq!(body["options"]["num_predict"], 64);
        assert_eq!(body["messages"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn parses_native_stream_events() {
        let anthropic = ProviderKind::Anthropic;
        assert_eq!(
            anthropic.parse(
                r#"data: {"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hi"}}"#
            ),
            StreamLine::Delta("Hi".into())
        );
        assert_eq!(anthropic.parse("event: message_stop"), StreamLine::Skip);
        assert_eq!(
            anthropic.parse(r#"data: {"type":"message_stop"}"#),
            StreamLine::Done
        );
        assert_eq!(
            anthropic.parse(
                r#"data: {"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#
            ),
            StreamLine::Fail("Overloaded".into())
        );
        assert_eq!(
            ProviderKind::Gemini.parse(
                r#"data: {"candidates":[{"content":{"parts":[{"text":"a"},{"text":"b"}]}}]}"#
            ),
            StreamLine::Delta("ab".into())
        );
        let ollama = ProviderKind::Ollama;
        assert_eq!(
            ollama.parse(r#"{"message":{"role":"assistant","content":"x"},"done":false}"#),
            StreamLine::Delta("x".into())
        );
        assert_eq!(
            ollama.parse(r#"{"message":{"role":"assistant","content":""},"done":true}"#),
            StreamLine::Done
        );
        assert_eq!(
            ollama.parse(r#"{"error":"model not found"}"#),
            StreamLine::Fail("model not found".into())
        );
    }
}
