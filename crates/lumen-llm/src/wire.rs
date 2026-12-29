mod write;

use lumen_core::Result;
use reqwest::RequestBuilder;
use reqwest::header::HeaderValue;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::client::{ChatRequest, Message, ProviderConfig};
use crate::content::Tools;

const ANTHROPIC_VERSION: &str = "2026-10-21";
const AZURE_API_VERSION: &str = "2024-10-21";
pub const CUT_AT_LIMIT: &str = "answer cut at the token limit";
const DECLINED: [&str; 7] = [
    "refusal",
    "content_filter",
    "safety",
    "recitation",
    "blocklist",
    "prohibited_content",
    "spii",
];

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
    Finish(String),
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
            Self::Anthropic => key_header(request, "x-api-key", key),
            Self::Gemini => key_header(request, "x-goog-api-key", key),
            Self::Azure => key_header(request, "api-key", key),
        }
    }

    pub fn body(self, model: &str, request: &ChatRequest) -> Value {
        match self {
            Self::Openai | Self::Azure => json!({
                "model": model,
                "messages": write::openai(&request.messages),
                "max_tokens": request.max_tokens,
                "temperature": request.temperature,
                "stream": true,
            }),
            Self::Anthropic => {
                let (system, turns) = split_system(&request.messages);
                let mut body = json!({
                    "model": model,
                    "max_tokens": request.max_tokens,
                    "messages": write::anthropic(&turns),
                    "stream": true,
                });
                if !system.is_empty() {
                    body["system"] = json!(system);
                }
                body
            }
            Self::Gemini => {
                let (system, turns) = split_system(&request.messages);
                let mut body = json!({
                    "contents": write::gemini(&turns),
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
                "messages": write::ollama(&request.messages),
                "stream": true,
                "options": {
                    "temperature": request.temperature,
                    "num_predict": request.max_tokens,
                },
            }),
        }
    }

    pub fn turn_body(self, model: &str, request: &ChatRequest, tools: &Tools) -> Result<Value> {
        write::images_come_from_users(request)?;
        let mut body = self.body(model, request);
        if matches!(self, Self::Openai | Self::Azure) {
            body["stream_options"] = json!({"include_usage": true});
        }
        write::add_tools(self, &mut body, tools)?;
        Ok(body)
    }

    pub fn parse(self, line: &str) -> StreamLine {
        let Some(data) = self.data(line) else {
            return StreamLine::Skip;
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
        }
        .filter(|text| !text.is_empty());
        match (self.stop(&value), text) {
            (Some(Stop::Cut(message)), _) => StreamLine::Fail(message),
            (Some(Stop::Complete), Some(text)) => StreamLine::Finish(text),
            (Some(Stop::Complete), None) => StreamLine::Done,
            (None, Some(text)) => StreamLine::Delta(text),
            (None, None) => StreamLine::Skip,
        }
    }

    pub(crate) fn data(self, line: &str) -> Option<&str> {
        let line = line.trim();
        match self {
            Self::Ollama => Some(line),
            _ => line.strip_prefix("data:").map(str::trim),
        }
    }

    pub(crate) fn stop_reason(self, value: &Value) -> Option<&str> {
        match self {
            Self::Openai | Self::Azure => value["choices"][0]["finish_reason"].as_str(),
            Self::Anthropic => value["delta"]["stop_reason"].as_str(),
            Self::Gemini => value["candidates"][0]["finishReason"].as_str(),
            Self::Ollama if value["done"] == true => {
                Some(value["done_reason"].as_str().unwrap_or("stop"))
            }
            Self::Ollama => None,
        }
    }

    pub(crate) fn declined(self, line: &str) -> bool {
        self.data(line)
            .and_then(|data| serde_json::from_str::<Value>(data).ok())
            .and_then(|value| Some(self.stop_reason(&value)?.to_lowercase()))
            .is_some_and(|reason| DECLINED.contains(&reason.as_str()))
    }

    fn stop(self, value: &Value) -> Option<Stop> {
        match self.stop_reason(value)? {
            "stop" | "STOP" | "end_turn" | "stop_sequence" | "FINISH_REASON_UNSPECIFIED" => {
                Some(Stop::Complete)
            }
            "tool_use" | "tool_calls" | "pause_turn" => Some(Stop::Complete),
            "length" | "max_tokens" | "MAX_TOKENS" => Some(Stop::Cut(CUT_AT_LIMIT.into())),
            other => Some(Stop::Cut(format!("answer cut: {}", other.to_lowercase()))),
        }
    }
}

fn key_header(request: RequestBuilder, name: &str, key: &str) -> RequestBuilder {
    match HeaderValue::from_str(key) {
        Ok(mut value) => {
            value.set_sensitive(true);
            request.header(name, value)
        }
        Err(_) => request.header(name, key),
    }
}

enum Stop {
    Complete,
    Cut(String),
}

fn split_system(messages: &[Message]) -> (String, Vec<&Message>) {
    let (system, turns): (Vec<&Message>, Vec<&Message>) =
        messages.iter().partition(|m| m.role == "system");
    let system = system
        .iter()
        .map(|m| m.content.text())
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

const OPENAI_ADDRESS: &str = "https://api.openai.com/v1";

impl ProviderConfig {
    fn is_at_openai(&self) -> bool {
        let openai = self.openai_address.as_deref().unwrap_or(OPENAI_ADDRESS);
        self.base_url.trim_end_matches('/') == openai.trim_end_matches('/')
    }

    pub(crate) fn fitted(&self, mut body: Value) -> Value {
        let Some(fields) = body.as_object_mut().filter(|_| self.is_at_openai()) else {
            return body;
        };
        let effort = fields
            .get("model")
            .and_then(Value::as_str)
            .and_then(|model| self.openai_effort.get(model));
        if effort.is_none_or(|effort| effort != "none") {
            fields.remove("temperature");
        }
        if let Some(effort) = effort {
            fields.insert("reasoning_effort".into(), json!(effort));
        }
        if let Some(limit) = fields.remove("max_tokens") {
            fields.insert("max_completion_tokens".into(), limit);
        }
        fields.insert("store".into(), json!(false));
        body
    }
}

pub fn parse_sse_line(line: &str) -> StreamLine {
    ProviderKind::Openai.parse(line)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn openai_fields_go_only_to_openai_at_its_own_address() {
        let at = |url: &str| {
            let config = ProviderConfig {
                openai_effort: [("m".into(), "none".into())].into(),
                ..ProviderConfig::openai("openai".into(), url.into(), "m".into())
            };
            config.fitted(json!({"max_tokens": 1}))
        };
        for hosted in ["https://api.openai.com/v1", "https://api.openai.com/v1/"] {
            assert_eq!(at(hosted)["max_completion_tokens"], 1, "{hosted}");
            assert_eq!(at(hosted)["store"], false, "{hosted}");
        }
        for own in [
            "http://127.0.0.1:8000/v1",
            "https://api.openai.com.example/v1",
        ] {
            assert_eq!(at(own), json!({"max_tokens": 1}), "{own}");
        }
    }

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
    fn a_plain_text_body_keeps_its_exact_bytes() {
        let openai = r#"{"max_tokens":64,"messages":[{"content":"cite","role":"system"},{"content":"q","role":"user"},{"content":"a","role":"assistant"}],"model":"m","stream":true,"temperature":0.20000000298023224}"#;
        for (kind, expected) in [
            (ProviderKind::Openai, openai),
            (ProviderKind::Azure, openai),
            (
                ProviderKind::Anthropic,
                r#"{"max_tokens":64,"messages":[{"content":"q","role":"user"},{"content":"a","role":"assistant"}],"model":"m","stream":true,"system":"cite"}"#,
            ),
            (
                ProviderKind::Gemini,
                r#"{"contents":[{"parts":[{"text":"q"}],"role":"user"},{"parts":[{"text":"a"}],"role":"model"}],"generationConfig":{"maxOutputTokens":64,"temperature":0.20000000298023224},"systemInstruction":{"parts":[{"text":"cite"}]}}"#,
            ),
            (
                ProviderKind::Ollama,
                r#"{"messages":[{"content":"cite","role":"system"},{"content":"q","role":"user"},{"content":"a","role":"assistant"}],"model":"m","options":{"num_predict":64,"temperature":0.20000000298023224},"stream":true}"#,
            ),
        ] {
            let sent = serde_json::to_string(&kind.body("m", &request())).unwrap();
            assert_eq!(sent, expected, "{kind:?}");
        }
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

    fn cut() -> StreamLine {
        StreamLine::Fail("answer cut at the token limit".into())
    }

    #[test]
    fn openai_and_azure_end_on_done_or_stop_and_fail_on_length() {
        for kind in [ProviderKind::Openai, ProviderKind::Azure] {
            assert_eq!(kind.parse("data: [DONE]"), StreamLine::Done);
            assert_eq!(
                kind.parse(r#"data: {"choices":[{"delta":{},"finish_reason":"stop"}]}"#),
                StreamLine::Done
            );
            assert_eq!(
                kind.parse(
                    r#"data: {"choices":[{"delta":{"content":"end"},"finish_reason":"stop"}]}"#
                ),
                StreamLine::Finish("end".into())
            );
            assert_eq!(
                kind.parse(
                    r#"data: {"choices":[{"delta":{"content":"x"},"finish_reason":"length"}]}"#
                ),
                cut()
            );
            assert_eq!(
                kind.parse(r#"data: {"choices":[{"delta":{},"finish_reason":"content_filter"}]}"#),
                StreamLine::Fail("answer cut: content_filter".into())
            );
        }
    }

    #[test]
    fn anthropic_ends_on_message_stop_and_fails_on_max_tokens() {
        let kind = ProviderKind::Anthropic;
        assert_eq!(
            kind.parse(r#"data: {"type":"message_stop"}"#),
            StreamLine::Done
        );
        assert_eq!(
            kind.parse(r#"data: {"type":"message_delta","delta":{"stop_reason":"end_turn"}}"#),
            StreamLine::Done
        );
        assert_eq!(
            kind.parse(r#"data: {"type":"message_delta","delta":{"stop_reason":"max_tokens"}}"#),
            cut()
        );
    }

    #[test]
    fn gemini_ends_on_stop_and_fails_on_max_tokens() {
        let kind = ProviderKind::Gemini;
        assert_eq!(
            kind.parse(
                r#"data: {"candidates":[{"content":{"parts":[{"text":"z"}]},"finishReason":"STOP"}]}"#
            ),
            StreamLine::Finish("z".into())
        );
        assert_eq!(
            kind.parse(
                r#"data: {"candidates":[{"content":{"parts":[{"text":"z"}]},"finishReason":"MAX_TOKENS"}]}"#
            ),
            cut()
        );
        assert_eq!(
            kind.parse(r#"data: {"candidates":[{"content":{"parts":[{"text":"z"}]}}]}"#),
            StreamLine::Delta("z".into())
        );
    }

    #[test]
    fn ollama_ends_on_done_and_fails_on_length() {
        let kind = ProviderKind::Ollama;
        assert_eq!(
            kind.parse(r#"{"message":{"content":""},"done":true,"done_reason":"stop"}"#),
            StreamLine::Done
        );
        assert_eq!(
            kind.parse(r#"{"message":{"content":"y"},"done":true}"#),
            StreamLine::Finish("y".into())
        );
        assert_eq!(
            kind.parse(r#"{"message":{"content":""},"done":true,"done_reason":"length"}"#),
            cut()
        );
    }
}
