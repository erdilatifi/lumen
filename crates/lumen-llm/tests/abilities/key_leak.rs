use std::io::Write;
use std::sync::{Arc, Mutex};

use crate::stub::{Ask, KEY, KINDS, Reply, Stub, calls, config, says, stream};
use futures::StreamExt;
use lumen_core::types::LlmPolicy;
use lumen_llm::{
    ChatRequest, LlmClient, Message, ProviderConfig, ProviderKind, Tools, test_abilities,
};
use serde_json::{Value, json};
use tracing::subscriber::DefaultGuard;

const KEY_VARIABLE: &str = "LUMEN_TEST_MARKED_KEY";
const TEST: &str = "key_leak::the_key_appears_in_no_error_log_or_capability_record";
const NOTE: &str = "a line that proves the log is read";

#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>);

impl Write for Log {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Log {
    fn start() -> (Self, DefaultGuard) {
        let log = Self::default();
        let writer = log.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .with_writer(move || writer.clone())
            .finish();
        (log, tracing::subscriber::set_default(subscriber))
    }

    fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }
}

fn shows_the_key(text: &str) -> bool {
    text.to_lowercase().contains(&KEY.to_lowercase())
}

fn echo() -> Value {
    json!({"error": {"message": format!("Incorrect API key provided: {KEY}"), "key": KEY}})
}

fn replies(kind: ProviderKind) -> Vec<Reply> {
    let error = stream(kind, &[echo()]);
    let cut = match kind {
        ProviderKind::Anthropic => {
            json!({"type": "message_delta", "delta": {"stop_reason": KEY}})
        }
        ProviderKind::Gemini => json!({"candidates": [{"finishReason": KEY}]}),
        ProviderKind::Ollama => json!({"done": true, "done_reason": KEY}),
        _ => json!({"choices": [{"delta": {}, "finish_reason": KEY}]}),
    };
    let bare = stream(kind, &[json!({"error": {"code": KEY}})]);
    let mut replies = vec![error, bare, stream(kind, &[cut])];
    replies.extend([400, 401, 403, 404].map(|status| Reply::json(status, &echo())));
    replies.push(says(kind, "ready").cut_short());
    replies
}

fn request() -> ChatRequest {
    ChatRequest {
        messages: vec![Message::user("hello")],
        model: None,
        max_tokens: 8,
        temperature: 0.0,
    }
}

async fn client_errors(config: &ProviderConfig) -> Vec<String> {
    let mut config = config.clone();
    config.api_key_env = Some(KEY_VARIABLE.into());
    let client = LlmClient::new(vec![config.clone()]).unwrap();
    let mut said = vec![format!("{config:?} {:?}", client.statuses())];
    let policy = LlmPolicy::RemoteAllowed;
    let answered = client.complete("p", policy, request()).await;
    said.push(format!("{answered:?} {}", answered.as_ref().unwrap_err()));
    match client.turn("p", policy, request(), &Tools::default()).await {
        Ok(mut turn) => {
            let mut failed = false;
            while let Some(event) = turn.events.next().await {
                failed |= event.is_err();
                said.push(format!("{event:?}"));
            }
            assert!(failed);
        }
        Err(error) => said.push(format!("{error:?} {error}")),
    }
    let judge = LlmClient::judge(config).unwrap();
    let judged = judge.complete("p", policy, request()).await;
    said.push(format!("{judged:?} {}", judged.as_ref().unwrap_err()));
    said
}

async fn record(config: &ProviderConfig, key: &str) -> String {
    let abilities = test_abilities(config, Some(key), None).await.unwrap();
    let problem = abilities.problem.map(|p| p.to_string());
    let stored = serde_json::to_string(&abilities).unwrap();
    format!("{abilities:?} {stored} {problem:?}")
}

async fn try_everything() {
    let (log, _guard) = Log::start();
    tracing::trace!("{NOTE}");
    let mut said = Vec::new();
    for kind in KINDS {
        for reply in replies(kind) {
            let stub = Stub::start(move |_| reply.clone()).await;
            let config = config(kind, &stub.url);
            said.extend(client_errors(&config).await);
            said.push(record(&config, KEY).await);
            assert!(stub.seen().iter().all(|seen| seen.head.contains(KEY)));
        }
        let stub = Stub::start(move |ask| match ask {
            Ask::Text => says(kind, KEY),
            Ask::Tool => calls(kind, KEY, &json!({"word": KEY})),
            Ask::Picture => says(kind, KEY),
            Ask::Limit(_) => Reply::json(200, &json!({"data": [{"id": KEY}]})),
        })
        .await;
        said.push(record(&config(kind, &stub.url), KEY).await);
        said.push(record(&config(kind, &stub.url), &format!("{KEY}\n")).await);
        said.push(record(&config(kind, "http://127.0.0.1:1"), KEY).await);
    }
    for text in said {
        assert!(!shows_the_key(&text), "{text}");
    }
    let log = log.text();
    assert!(log.contains(NOTE));
    assert!(log.contains("provider failed"));
    let leak = log.lines().find(|line| shows_the_key(line));
    assert_eq!(leak, None);
}

#[tokio::test]
async fn the_key_appears_in_no_error_log_or_capability_record() {
    if std::env::var(KEY_VARIABLE).is_ok() {
        return try_everything().await;
    }
    let output = tokio::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", TEST])
        .env(KEY_VARIABLE, KEY)
        .output()
        .await
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
}
