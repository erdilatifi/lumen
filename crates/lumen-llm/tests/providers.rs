use lumen_core::types::LlmPolicy;
use lumen_llm::{ChatRequest, LlmClient, Message, ProviderConfig, Tools, test_abilities};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::oneshot;

const SHIPPED: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../configs/providers.yaml"
));
const KEY_VARIABLE: &str = "CARGO_PKG_NAME";
const KEY: &str = env!("CARGO_PKG_NAME");

const OPENAI_STYLE: &str = "data: {\"choices\":[{\"delta\":{\"content\":\"yes\"}}]}\n\n\
    data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n";
const ANTHROPIC: &str = "data: {\"type\":\"content_block_delta\",\"index\":0,\
    \"delta\":{\"type\":\"text_delta\",\"text\":\"yes\"}}\n\n\
    data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"}}\n\n\
    data: {\"type\":\"message_stop\"}\n\n";

struct Sent {
    head: String,
    body: Value,
}

async fn answering(reply: &'static str) -> (String, oneshot::Receiver<Sent>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let (sent, seen) = oneshot::channel();
    tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut bytes = Vec::new();
        let mut chunk = [0u8; 4096];
        let request = loop {
            let read = socket.read(&mut chunk).await.unwrap();
            assert!(read > 0, "the request ended early");
            bytes.extend_from_slice(&chunk[..read]);
            let text = String::from_utf8_lossy(&bytes);
            if let Some((head, body)) = text.split_once("\r\n\r\n")
                && let Ok(body) = serde_json::from_str(body)
            {
                break Sent {
                    head: head.to_lowercase(),
                    body,
                };
            }
        };
        let response = format!(
            "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n{reply}"
        );
        socket.write_all(response.as_bytes()).await.unwrap();
        socket.shutdown().await.unwrap();
        sent.send(request).ok();
    });
    (url, seen)
}

fn shipped(name: &str) -> ProviderConfig {
    let file: Value = serde_yaml_ng::from_str(SHIPPED).unwrap();
    let entry = file["providers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == name)
        .unwrap_or_else(|| panic!("{name} is not shipped"));
    serde_json::from_value(entry.clone()).unwrap()
}

fn pointed(name: &str, url: String) -> ProviderConfig {
    ProviderConfig {
        base_url: url.clone(),
        openai_address: (name == "openai").then_some(url),
        api_key_env: Some(KEY_VARIABLE.into()),
        ..shipped(name)
    }
}

#[tokio::test]
async fn a_persons_own_address_gets_no_field_only_openai_knows() {
    let (url, seen) = answering(OPENAI_STYLE).await;
    let config = ProviderConfig {
        openai_address: None,
        ..pointed("openai", url)
    };
    LlmClient::new(vec![config])
        .unwrap()
        .complete("openai", LlmPolicy::RemoteAllowed, request())
        .await
        .unwrap();
    assert_eq!(
        seen.await.unwrap().body,
        json!({
            "model": "gpt-6-luna",
            "messages": [{"role": "user", "content": "q"}],
            "max_tokens": 64,
            "temperature": 0.5,
            "stream": true,
            "stream_options": {"include_usage": true},
        })
    );
}

fn request() -> ChatRequest {
    ChatRequest {
        messages: vec![Message::user("q")],
        model: None,
        max_tokens: 64,
        temperature: 0.5,
    }
}

async fn asked(name: &str, reply: &'static str) -> Sent {
    let (url, seen) = answering(reply).await;
    let answer = LlmClient::new(vec![pointed(name, url)])
        .unwrap()
        .complete(name, LlmPolicy::RemoteAllowed, request())
        .await
        .unwrap();
    assert_eq!(answer, "yes", "{name}");
    seen.await.unwrap()
}

#[tokio::test]
async fn openai_gets_its_own_token_limit_and_is_asked_to_keep_nothing() {
    let sent = asked("openai", OPENAI_STYLE).await;
    assert!(sent.head.starts_with("post /chat/completions "));
    assert!(sent.head.contains(&format!("authorization: bearer {KEY}")));
    assert_eq!(
        sent.body,
        json!({
            "model": "gpt-6-luna",
            "messages": [{"role": "user", "content": "q"}],
            "max_completion_tokens": 64,
            "reasoning_effort": "none",
            "temperature": 0.5,
            "store": false,
            "stream": true,
            "stream_options": {"include_usage": true},
        })
    );
}

#[tokio::test]
async fn a_tool_turn_and_the_ability_test_ask_openai_the_same_way() {
    let (url, turn) = answering(OPENAI_STYLE).await;
    LlmClient::new(vec![pointed("openai", url)])
        .unwrap()
        .turn(
            "openai",
            LlmPolicy::RemoteAllowed,
            request(),
            &Tools::default(),
        )
        .await
        .unwrap();
    let (url, ability) = answering(OPENAI_STYLE).await;
    test_abilities(&pointed("openai", url), Some(KEY), None)
        .await
        .unwrap();
    for sent in [turn.await.unwrap(), ability.await.unwrap()] {
        assert_eq!(sent.body["reasoning_effort"], "none");
        assert!(sent.body["max_completion_tokens"].is_u64());
        assert_eq!(sent.body.get("max_tokens"), None);
        assert_eq!(sent.body["store"], false);
    }
}

#[tokio::test]
async fn google_and_openrouter_are_asked_in_the_openai_form() {
    for name in ["gemini", "openrouter"] {
        let sent = asked(name, OPENAI_STYLE).await;
        assert!(sent.head.starts_with("post /chat/completions "), "{name}");
        assert!(
            sent.head.contains(&format!("authorization: bearer {KEY}")),
            "{name}"
        );
        assert_eq!(sent.body["model"], shipped(name).model, "{name}");
        assert_eq!(sent.body["max_tokens"], 64, "{name}");
        assert_eq!(sent.body.get("store"), None, "{name}");
    }
}

#[tokio::test]
async fn anthropic_is_asked_in_its_own_form() {
    let sent = asked("anthropic", ANTHROPIC).await;
    assert!(sent.head.starts_with("post /messages "));
    assert!(sent.head.contains(&format!("x-api-key: {KEY}")));
    assert!(sent.head.contains("anthropic-version: "));
    assert_eq!(sent.body["model"], shipped("anthropic").model);
    assert_eq!(sent.body["max_tokens"], 64);
}

fn without_an_effort(model: &str) -> Value {
    json!({
        "model": model,
        "messages": [{"role": "user", "content": "q"}],
        "max_completion_tokens": 64,
        "store": false,
        "stream": true,
        "stream_options": {"include_usage": true},
    })
}

#[tokio::test]
async fn a_model_named_in_the_request_does_not_get_the_effort_of_another_model() {
    let (url, seen) = answering(OPENAI_STYLE).await;
    let named = ChatRequest {
        model: Some("gpt-6.2-sol".into()),
        ..request()
    };
    LlmClient::new(vec![pointed("openai", url)])
        .unwrap()
        .complete("openai", LlmPolicy::RemoteAllowed, named)
        .await
        .unwrap();
    assert_eq!(seen.await.unwrap().body, without_an_effort("gpt-6.2-sol"));
}

#[tokio::test]
async fn a_connection_to_another_model_does_not_get_the_effort_of_the_shipped_one() {
    let (url, seen) = answering(OPENAI_STYLE).await;
    let config = ProviderConfig {
        model: "gpt-6.2-sol".into(),
        ..pointed("openai", url)
    };
    LlmClient::new(vec![config])
        .unwrap()
        .complete("openai", LlmPolicy::RemoteAllowed, request())
        .await
        .unwrap();
    assert_eq!(seen.await.unwrap().body, without_an_effort("gpt-6.2-sol"));
}

#[tokio::test]
async fn a_key_alone_never_sends_a_default_request_to_openai() {
    let (url, mut seen) = answering(OPENAI_STYLE).await;
    let client = LlmClient::new(vec![pointed("openai", url)]).unwrap();
    client
        .complete("default", LlmPolicy::RemoteAllowed, request())
        .await
        .unwrap_err();
    assert!(seen.try_recv().is_err());
}

#[tokio::test]
async fn a_reasoning_effort_other_than_none_leaves_the_temperature_out() {
    let (url, seen) = answering(OPENAI_STYLE).await;
    let config = ProviderConfig {
        openai_effort: [("gpt-6-luna".into(), "low".into())].into(),
        ..pointed("openai", url)
    };
    LlmClient::new(vec![config])
        .unwrap()
        .complete("openai", LlmPolicy::RemoteAllowed, request())
        .await
        .unwrap();
    let sent = seen.await.unwrap();
    assert_eq!(sent.body["reasoning_effort"], "low");
    assert_eq!(sent.body.get("temperature"), None);
}
