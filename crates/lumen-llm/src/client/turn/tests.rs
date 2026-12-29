use std::sync::atomic::Ordering;

use serde_json::json;

use super::*;
use crate::client::tests::{capturing_server, provider, raw_reply_server, recording_listener};
use crate::client::{Message, Served, cache_key};
use crate::content::{ToolChoice, ToolDef, Turn, Usage};

const OPENAI: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/openai-two-calls.handmade.sse"
));
const ANTHROPIC: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/anthropic-two-calls.handmade.sse"
));
const GEMINI: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/gemini-two-calls.handmade.sse"
));
const OLLAMA: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/ollama-two-calls.handmade.ndjson"
));

const FIXTURES: [(ProviderKind, &str); 5] = [
    (ProviderKind::Openai, OPENAI),
    (ProviderKind::Azure, OPENAI),
    (ProviderKind::Anthropic, ANTHROPIC),
    (ProviderKind::Gemini, GEMINI),
    (ProviderKind::Ollama, OLLAMA),
];

fn request() -> ChatRequest {
    ChatRequest {
        messages: vec![Message::user("look")],
        model: None,
        max_tokens: 64,
        temperature: 0.0,
    }
}

fn tools(choice: ToolChoice) -> Tools {
    Tools {
        defs: vec![ToolDef {
            name: "read_file".into(),
            description: "Reads a file".into(),
            parameters: json!({"type": "object"}),
        }],
        choice,
    }
}

fn client(kind: ProviderKind, url: &str) -> LlmClient {
    let mut config = provider("p", url, None);
    config.kind = kind;
    LlmClient::new(vec![config]).unwrap()
}

fn reply(status: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\ncontent-type: text/event-stream\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    )
}

struct Read {
    live: String,
    unseen: usize,
    turn: Option<Turn>,
    failure: Option<String>,
}

async fn read(client: &LlmClient) -> Read {
    let mut generation = client
        .turn(
            "default",
            LlmPolicy::LocalOnly,
            request(),
            &tools(ToolChoice::Auto),
        )
        .await
        .unwrap();
    let mut read = Read {
        live: String::new(),
        unseen: 0,
        turn: None,
        failure: None,
    };
    while let Some(event) = generation.events.next().await {
        match event {
            Ok(TurnEvent::Text(text)) => read.live.push_str(&text),
            Ok(TurnEvent::Unseen(size)) => read.unseen += size,
            Ok(TurnEvent::Done(turn)) => read.turn = Some(turn),
            Err(error) => read.failure = Some(error.to_string()),
        }
    }
    read
}

#[tokio::test]
async fn every_kind_streams_text_and_ends_with_the_whole_turn() {
    for (kind, stream) in FIXTURES {
        let (url, server) = capturing_server(stream).await;
        let read = read(&client(kind, &url)).await;
        let (_, body) = server.await.unwrap();
        assert!(body.contains(r#""tools""#), "{kind:?}: {body}");
        assert_eq!(read.failure, None, "{kind:?}");
        assert_eq!(read.live, "Looking.", "{kind:?}");
        assert!(read.unseen > 0, "{kind:?}");
        let turn = read.turn.unwrap();
        let names: Vec<_> = turn.calls().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["read_file", "list_dir"], "{kind:?}");
        assert_eq!(
            turn.usage,
            Usage {
                input: Some(31),
                output: Some(17)
            },
            "{kind:?}"
        );
    }
}

#[tokio::test]
async fn a_cut_stream_gives_an_error_and_no_turn() {
    for (kind, stream) in FIXTURES {
        let cut: String = stream
            .lines()
            .take_while(|line| {
                ![
                    r#""finish_reason":"tool_calls""#,
                    r#""stop_reason""#,
                    r#""finishReason""#,
                    r#""done":true"#,
                ]
                .iter()
                .any(|end| line.contains(end))
            })
            .map(|line| format!("{line}\n"))
            .collect();
        let (url, _server) = capturing_server(&cut).await;
        let read = read(&client(kind, &url)).await;
        assert!(read.turn.is_none(), "{kind:?}");
        let failure = read.failure.unwrap();
        assert!(
            failure.contains("p: stream ended before completion"),
            "{kind:?}: {failure}"
        );
    }
}

#[tokio::test]
async fn an_error_event_names_the_provider() {
    let (url, _server) =
        capturing_server("data: {\"error\":{\"message\":\"overloaded\"}}\n\n").await;
    let read = read(&client(ProviderKind::Openai, &url)).await;
    assert!(read.turn.is_none());
    assert!(read.failure.unwrap().contains("p: overloaded"));
}

#[tokio::test]
async fn stream_refuses_a_tool_call_instead_of_answering_nothing() {
    for (kind, stream) in FIXTURES {
        let (url, _server) = capturing_server(stream).await;
        let refused = client(kind, &url)
            .complete("p", LlmPolicy::LocalOnly, request())
            .await;
        assert!(
            matches!(&refused, Err(Error::Upstream(m)) if m.contains("tool call")),
            "{kind:?}: {refused:?}"
        );
    }
}

#[tokio::test]
async fn a_judge_or_a_no_llm_policy_sends_no_turn() {
    let (url, seen) = recording_listener().await;
    let judge = LlmClient::judge(provider("p", &url, None)).unwrap();
    let plain = client(ProviderKind::Openai, &url);
    for (client, policy) in [(&judge, LlmPolicy::LocalOnly), (&plain, LlmPolicy::NoLlm)] {
        let refused = client
            .turn("p", policy, request(), &tools(ToolChoice::Auto))
            .await;
        assert!(matches!(refused, Err(Error::Policy(_))));
    }
    assert_eq!(seen.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_choice_the_provider_cannot_take_sends_nothing() {
    let (url, seen) = recording_listener().await;
    let refused = client(ProviderKind::Ollama, &url)
        .turn(
            "p",
            LlmPolicy::LocalOnly,
            request(),
            &tools(ToolChoice::Required),
        )
        .await;
    assert!(matches!(refused, Err(Error::Invalid(_))));
    assert_eq!(seen.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_refused_request_names_the_provider_and_the_status() {
    let url = raw_reply_server(reply("400 Bad Request", "no tools here")).await;
    let refused = client(ProviderKind::Openai, &url)
        .turn(
            "p",
            LlmPolicy::LocalOnly,
            request(),
            &tools(ToolChoice::Auto),
        )
        .await;
    assert!(
        matches!(&refused, Err(Error::Upstream(m)) if m.starts_with("p: The provider refused this request.") && m.contains("HTTP 400") && !m.contains("no tools here"))
    );
}

#[tokio::test]
async fn a_failed_turn_does_not_move_to_the_next_provider() {
    let refusing = raw_reply_server(reply("400 Bad Request", "")).await;
    let (url, seen) = recording_listener().await;
    let client = LlmClient::new(vec![
        provider("first", &refusing, None),
        provider("second", &url, None),
    ])
    .unwrap();
    let refused = client
        .turn(
            "first",
            LlmPolicy::LocalOnly,
            request(),
            &tools(ToolChoice::Auto),
        )
        .await;
    assert!(matches!(&refused, Err(Error::Upstream(m)) if m.starts_with("first: ")));
    assert_eq!(seen.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_turn_neither_reads_nor_writes_the_cache() {
    let answer = "data: {\"choices\":[{\"delta\":{\"content\":\"fresh\"}}]}\n\ndata: [DONE]\n\n";
    let url = raw_reply_server(reply("200 OK", answer)).await;
    let client = client(ProviderKind::Openai, &url);
    let served = Served::by(&client.providers[0], "m");
    client.remember(&served, &request(), "stored");
    assert_eq!(read(&client).await.live, "fresh");
    assert_eq!(client.cache_stats(), (0, 0));
    assert_eq!(
        client.cache.get(&cache_key("p", "m", &request())),
        Some("stored".into())
    );
}
