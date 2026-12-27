use std::sync::{Arc, Mutex};
use std::time::Duration;

use lumen_llm::{ProviderConfig, ProviderKind};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

pub const KEY: &str = "Marked-Key-7F3a9C51e2";
pub const KINDS: [ProviderKind; 5] = [
    ProviderKind::Openai,
    ProviderKind::Anthropic,
    ProviderKind::Gemini,
    ProviderKind::Ollama,
    ProviderKind::Azure,
];

pub enum Ask {
    Text,
    Tool,
    Picture,
    Limit(String),
}

#[derive(Clone)]
pub enum Reply {
    Json { status: u16, body: String },
    Stream { lines: Vec<String>, whole: bool },
    Page,
    Flood(&'static str),
    Silence,
}

impl Reply {
    pub fn json(status: u16, body: &Value) -> Self {
        Self::Json {
            status,
            body: body.to_string(),
        }
    }

    pub fn without_ending(self) -> Self {
        match self {
            Self::Stream { mut lines, whole } => {
                lines.truncate(1);
                Self::Stream { lines, whole }
            }
            other => other,
        }
    }

    pub fn cut_short(self) -> Self {
        match self.without_ending() {
            Self::Stream { lines, .. } => Self::Stream {
                lines,
                whole: false,
            },
            other => other,
        }
    }

    fn bytes(&self) -> Option<String> {
        match self {
            Self::Json { status, body } => Some(format!(
                "HTTP/1.1 {status} Stub\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            )),
            Self::Stream { lines, whole } => {
                let mut text = String::from(
                    "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ntransfer-encoding: chunked\r\nconnection: close\r\n\r\n",
                );
                for line in lines {
                    text += &format!("{:x}\r\n{line}\n\n\r\n", line.len() + 2);
                }
                if *whole {
                    text += "0\r\n\r\n";
                }
                Some(text)
            }
            Self::Page => Some(
                "HTTP/1.1 200 OK\r\ncontent-type: text/html; charset=utf-8\r\ncontent-length: 13\r\nconnection: close\r\n\r\n<html></html>"
                    .into(),
            ),
            Self::Flood(_) => Some(
                "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n"
                    .into(),
            ),
            Self::Silence => None,
        }
    }
}

#[derive(Clone)]
pub struct Seen {
    pub head: String,
}

impl Seen {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.head.lines().find_map(|line| {
            let (found, value) = line.split_once(':')?;
            found.eq_ignore_ascii_case(name).then(|| value.trim())
        })
    }
}

pub struct Stub {
    pub url: String,
    seen: Arc<Mutex<Vec<Seen>>>,
}

impl Stub {
    pub async fn start(answer: impl Fn(&Ask) -> Reply + Send + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let kept = seen.clone();
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let (head, body) = read_request(&mut socket).await;
                let ask = asked(&head, &body);
                kept.lock().unwrap().push(Seen { head });
                let reply = answer(&ask);
                match reply.bytes() {
                    Some(bytes) => {
                        let _ = socket.write_all(bytes.as_bytes()).await;
                        if let Reply::Flood(text) = reply {
                            let text = text.repeat(1024);
                            while socket.write_all(text.as_bytes()).await.is_ok() {}
                        }
                        let _ = socket.shutdown().await;
                    }
                    None => tokio::time::sleep(Duration::from_secs(60)).await,
                }
            }
        });
        Self { url, seen }
    }

    pub fn seen(&self) -> Vec<Seen> {
        self.seen.lock().unwrap().clone()
    }
}

async fn read_request(socket: &mut TcpStream) -> (String, String) {
    let mut bytes = Vec::new();
    loop {
        let text = String::from_utf8_lossy(&bytes);
        if let Some((head, body)) = text.split_once("\r\n\r\n") {
            let head = head.to_string();
            let length = Seen { head: head.clone() }
                .header("content-length")
                .map_or(0, |n| n.parse().unwrap());
            if body.len() >= length {
                return (head, body.to_string());
            }
        }
        if socket.read_buf(&mut bytes).await.unwrap_or(0) == 0 {
            return (String::new(), String::new());
        }
    }
}

fn asked(head: &str, body: &str) -> Ask {
    if head.starts_with("GET ") {
        let path = head.split(' ').nth(1).unwrap_or_default();
        return Ask::Limit(path.into());
    }
    let body: Value = serde_json::from_str(body).unwrap_or_default();
    if !body["tools"].is_null() {
        Ask::Tool
    } else if body.to_string().contains("iVBOR") {
        Ask::Picture
    } else {
        Ask::Text
    }
}

pub fn config(kind: ProviderKind, url: &str) -> ProviderConfig {
    serde_json::from_value(json!({
        "name": "p",
        "base_url": url,
        "model": "m",
        "timeout_secs": 5,
        "kind": kind,
    }))
    .unwrap()
}

pub fn stream(kind: ProviderKind, events: &[Value]) -> Reply {
    let mut lines: Vec<String> = events
        .iter()
        .map(|event| match kind {
            ProviderKind::Ollama => event.to_string(),
            _ => format!("data: {event}"),
        })
        .collect();
    if matches!(kind, ProviderKind::Openai | ProviderKind::Azure) {
        lines.push("data: [DONE]".into());
    }
    Reply::Stream { lines, whole: true }
}

pub fn says(kind: ProviderKind, text: &str) -> Reply {
    let events = match kind {
        ProviderKind::Openai | ProviderKind::Azure => vec![
            json!({"choices": [{"index": 0, "delta": {"content": text}}]}),
            json!({"choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}]}),
        ],
        ProviderKind::Anthropic => vec![
            json!({"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": text}}),
            json!({"type": "message_delta", "delta": {"stop_reason": "end_turn"}}),
            json!({"type": "message_stop"}),
        ],
        ProviderKind::Gemini => vec![
            json!({"candidates": [{"content": {"parts": [{"text": text}]}}]}),
            json!({"candidates": [{"content": {"parts": []}, "finishReason": "STOP"}]}),
        ],
        ProviderKind::Ollama => vec![
            json!({"message": {"role": "assistant", "content": text}, "done": false}),
            json!({"message": {"content": ""}, "done": true, "done_reason": "stop"}),
        ],
    };
    stream(kind, &events)
}

pub fn calls(kind: ProviderKind, tool: &str, input: &Value) -> Reply {
    let events = match kind {
        ProviderKind::Openai | ProviderKind::Azure => vec![
            json!({"choices": [{"index": 0, "delta": {"tool_calls": [{"index": 0, "id": "a", "type": "function", "function": {"name": tool, "arguments": input.to_string()}}]}}]}),
            json!({"choices": [{"index": 0, "delta": {}, "finish_reason": "tool_calls"}]}),
        ],
        ProviderKind::Anthropic => vec![
            json!({"type": "content_block_start", "index": 0, "content_block": {"type": "tool_use", "id": "a", "name": tool, "input": {}}}),
            json!({"type": "content_block_delta", "index": 0, "delta": {"type": "input_json_delta", "partial_json": input.to_string()}}),
            json!({"type": "message_delta", "delta": {"stop_reason": "tool_use"}}),
            json!({"type": "message_stop"}),
        ],
        ProviderKind::Gemini => vec![json!({"candidates": [{
            "content": {"parts": [{"functionCall": {"name": tool, "args": input}}]},
            "finishReason": "STOP",
        }]})],
        ProviderKind::Ollama => vec![
            json!({"message": {"content": "", "tool_calls": [{"function": {"name": tool, "arguments": input}}]}, "done": false}),
            json!({"message": {"content": ""}, "done": true, "done_reason": "stop"}),
        ],
    };
    stream(kind, &events)
}
