use std::sync::Arc;
use std::sync::atomic::Ordering;

use serde_json::json;

use super::*;
use crate::client::tests::{capturing_server, provider, raw_reply_server, recording_listener};
use crate::client::{Message, Served, cache_key};
use crate::content::{ToolChoice, ToolDef, Turn, Usage};
use crate::meter::{Call, Meter, Outcome};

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
                output: Some(17),
                ..Usage::default()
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

#[derive(Default)]
struct Counting {
    refuse: bool,
    used: std::sync::Mutex<Vec<(Call, Outcome)>>,
}

impl Meter for Counting {
    fn start(&self, _: &Call, _: Usage) -> Result<i64> {
        if self.refuse {
            return Err(Error::SpendingLimit("limit reached".into()));
        }
        Ok(0)
    }

    fn settle(&self, call: &Call, _: i64, outcome: Outcome) {
        self.used.lock().unwrap().push((call.clone(), outcome));
    }
}

fn counted(url: &str, meter: &Arc<Counting>) -> LlmClient {
    client(ProviderKind::Openai, url).with_meter(meter.clone())
}

fn said(chunks: &[serde_json::Value]) -> String {
    chunks
        .iter()
        .map(|chunk| format!("data: {chunk}\n\n"))
        .chain(["data: [DONE]\n\n".to_owned()])
        .collect()
}

#[tokio::test]
async fn a_text_reply_reports_the_counts_that_follow_its_end() {
    let body = said(&[
        json!({"choices": [{"delta": {"content": "Hi"}, "finish_reason": "stop"}]}),
        json!({"choices": [], "usage": {"prompt_tokens": 12, "completion_tokens": 3}}),
    ]);
    let (url, server) = capturing_server(&body).await;
    let meter = Arc::new(Counting::default());
    let reply = counted(&url, &meter)
        .complete("p", LlmPolicy::LocalOnly, request())
        .await;
    assert_eq!(reply.unwrap(), "Hi");
    assert!(server.await.unwrap().1.contains("include_usage"));
    let used = meter.used.lock().unwrap();
    let counts = Usage {
        input: Some(12),
        output: Some(3),
        ..Usage::default()
    };
    assert_eq!(used.len(), 1);
    assert_eq!(used[0].1, Outcome::Counted(counts));
    assert_eq!(used[0].0.name, "p");
}

#[tokio::test]
async fn a_reply_without_counts_is_unknown_and_not_zero() {
    let body = said(&[json!({"choices": [{"delta": {"content": "Hi"}}]})]);
    let (url, _server) = capturing_server(&body).await;
    let meter = Arc::new(Counting::default());
    let client = counted(&url, &meter);
    client
        .complete("p", LlmPolicy::LocalOnly, request())
        .await
        .unwrap();
    client
        .complete("p", LlmPolicy::LocalOnly, request())
        .await
        .unwrap();
    let used = meter.used.lock().unwrap();
    assert_eq!(used.len(), 1, "a kept reply costs nothing");
    assert!(matches!(
        used[0].1,
        Outcome::Estimated(usage) if usage.input > Some(0) && usage.output > Some(0)
    ));
}

#[tokio::test]
async fn a_tool_turn_reports_its_counts() {
    let (url, _server) = capturing_server(OPENAI).await;
    let meter = Arc::new(Counting::default());
    read(&counted(&url, &meter)).await;
    let used = meter.used.lock().unwrap();
    assert_eq!(used.len(), 1);
    assert!(matches!(
        used[0].1,
        Outcome::Counted(Usage {
            input: Some(31),
            output: Some(17),
            ..
        })
    ));
}

#[tokio::test]
async fn a_refused_call_sends_nothing() {
    let (url, listener) = recording_listener().await;
    let meter = Arc::new(Counting {
        refuse: true,
        ..Counting::default()
    });
    let client = counted(&url, &meter);
    let text = client.stream("p", LlmPolicy::LocalOnly, request()).await;
    assert!(matches!(text, Err(Error::SpendingLimit(_))));
    let turn = client
        .turn(
            "p",
            LlmPolicy::LocalOnly,
            request(),
            &tools(ToolChoice::Auto),
        )
        .await;
    assert!(matches!(turn, Err(Error::SpendingLimit(_))));
    assert!(meter.used.lock().unwrap().is_empty());
    assert_eq!(listener.load(Ordering::SeqCst), 0);
}

async fn answering(replies: Vec<String>) -> (String, tokio::task::JoinHandle<Vec<String>>) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        let mut seen = Vec::new();
        for reply in replies {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            let mut buffer = [0u8; 4096];
            loop {
                let n = socket.read(&mut buffer).await.unwrap();
                request.extend_from_slice(&buffer[..n]);
                let text = String::from_utf8_lossy(&request);
                let complete = text.split_once("\r\n\r\n").is_some_and(|(_, body)| {
                    serde_json::from_str::<serde_json::Value>(body).is_ok()
                });
                if complete || n == 0 {
                    break;
                }
            }
            seen.push(String::from_utf8_lossy(&request).into_owned());
            socket.write_all(reply.as_bytes()).await.unwrap();
        }
        seen
    });
    (url, server)
}

#[tokio::test]
async fn a_server_that_refuses_stream_options_is_asked_again_without_them() {
    for status in ["400 Bad Request", "422 Unprocessable Entity"] {
        let refused = reply(
            status,
            r#"{"error":{"message":"unknown field stream_options"}}"#,
        );
        let answer = reply(
            "200 OK",
            &said(&[json!({"choices": [{"delta": {"content": "Hi"}}]})]),
        );
        let (url, server) = answering(vec![refused, answer.clone(), answer]).await;
        let meter = Arc::new(Counting::default());
        let client = counted(&url, &meter);
        let first = client.complete("p", LlmPolicy::LocalOnly, request()).await;
        assert_eq!(first.unwrap(), "Hi");
        let other = ChatRequest {
            max_tokens: request().max_tokens + 1,
            ..request()
        };
        client
            .complete("p", LlmPolicy::LocalOnly, other)
            .await
            .unwrap();
        let asked = server.await.unwrap();
        let with: Vec<bool> = asked.iter().map(|a| a.contains("stream_options")).collect();
        assert_eq!(with, [true, false, false]);
    }
}

#[tokio::test]
async fn a_request_the_server_turns_down_is_settled_as_refused() {
    let (url, _server) = answering(vec![reply("404 Not Found", "{}")]).await;
    let meter = Arc::new(Counting::default());
    let asked = counted(&url, &meter)
        .complete("p", LlmPolicy::LocalOnly, request())
        .await;
    assert!(asked.is_err());
    assert_eq!(meter.used.lock().unwrap()[0].1, Outcome::Refused);
}

#[tokio::test]
async fn an_answer_stopped_midway_is_settled_as_an_estimate_of_what_arrived() {
    let body = said(&[
        json!({"choices": [{"delta": {"content": "Hello there"}}]}),
        json!({"choices": [{"delta": {"content": " and more"}}]}),
    ]);
    let (url, _server) = answering(vec![reply("200 OK", &body)]).await;
    let meter = Arc::new(Counting::default());
    let mut answer = counted(&url, &meter)
        .stream("p", LlmPolicy::LocalOnly, request())
        .await
        .unwrap();
    answer.tokens.next().await.unwrap().unwrap();
    drop(answer);
    let used = meter.used.lock().unwrap();
    let Outcome::Estimated(usage) = used[0].1 else {
        panic!("{:?}", used[0].1);
    };
    assert!(usage.input > Some(0));
    assert_eq!(usage.output, Some(4));
}
