use std::io::Write;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use axum::Router;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Redirect};
use axum::routing::post;
use lumen_server::mock::{self, MockOptions};
use lumen_server::proxy::upstream::key_from_env;
use lumen_server::proxy::{self, Mode, NO_EVIDENCE_LINE, NoEvidence, ProxyConfig, ProxyState};
use serde_json::{Value, json};
use tokio::net::TcpListener;

const TOKEN: &str = "0123456789abcdef0123456789abcdef-test";
const KEY: &str = "sk-upstream-secret-key";
const PASSAGE: &str = "The Eiffel Tower is 330 metres tall.";

type Seen = Arc<Mutex<Vec<(HeaderMap, Value)>>>;

async fn spawn(router: Router) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    format!("http://{addr}")
}

fn config(upstream: &str) -> ProxyConfig {
    ProxyConfig::new(format!("{upstream}/v1"), TOKEN)
}

async fn start(config: ProxyConfig) -> String {
    let state = Arc::new(ProxyState::new(config, None).unwrap());
    spawn(proxy::router(state)).await
}

async fn mock(reply: &str) -> String {
    spawn(mock::router(MockOptions {
        reply: Some(reply.into()),
        ..MockOptions::default()
    }))
    .await
}

fn completion(content: &str) -> Value {
    json!({ "id": "up", "object": "chat.completion", "model": "m",
        "choices": [{ "index": 0, "message": { "role": "assistant", "content": content }, "finish_reason": "stop" }] })
}

async fn recording(reply: &'static str) -> (String, Seen) {
    let seen: Seen = Arc::default();
    let log = seen.clone();
    let router = Router::new().route(
        "/v1/chat/completions",
        post(
            move |headers: HeaderMap, axum::Json(body): axum::Json<Value>| {
                let log = log.clone();
                async move {
                    log.lock().unwrap().push((headers, body));
                    axum::Json(completion(reply))
                }
            },
        ),
    );
    (spawn(router).await, seen)
}

fn grounded() -> Value {
    json!({ "model": "m", "messages": [
        { "role": "system", "content": PASSAGE },
        { "role": "user", "content": "How tall is the Eiffel Tower?" }
    ] })
}

fn ask(proxy: &str, body: &Value) -> reqwest::RequestBuilder {
    reqwest::Client::new()
        .post(format!("{proxy}/v1/chat/completions"))
        .bearer_auth(TOKEN)
        .json(body)
}

fn header(response: &reqwest::Response, name: &str) -> String {
    response
        .headers()
        .get(name)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_string()
}

#[tokio::test]
async fn proxy_filter_verifies_a_grounded_answer() {
    let proxy = start(config(&mock(PASSAGE).await)).await;
    let response = ask(&proxy, &grounded()).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(header(&response, "x-lumen-status"), "verified");
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["choices"][0]["message"]["content"], PASSAGE);
    assert_eq!(body["lumen"]["status"], "verified");
    assert_eq!(body["lumen"]["mode"], "filter");
    assert_eq!(body["lumen"]["evidence"]["system"], 1);
}

#[tokio::test]
async fn proxy_filter_abstains_on_an_unsupported_answer() {
    let proxy = start(config(
        &mock("Bananas grow on the moon in purple clusters.").await,
    ))
    .await;
    let response = ask(&proxy, &grounded()).send().await.unwrap();
    assert_eq!(header(&response, "x-lumen-status"), "abstained");
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["choices"][0]["message"]["content"], proxy::ABSTENTION);
}

#[tokio::test]
async fn proxy_no_evidence_passes_marked_or_blocks() {
    let upstream = mock("An answer.").await;
    let bare = json!({ "model": "m", "messages": [{ "role": "user", "content": "hi" }] });
    let proxy = start(config(&upstream)).await;
    let response = ask(&proxy, &bare).send().await.unwrap();
    assert_eq!(header(&response, "x-lumen-status"), "unverified");
    assert_eq!(header(&response, "x-lumen-reason"), "no_evidence");
    let body: Value = response.json().await.unwrap();
    let content = body["choices"][0]["message"]["content"].as_str().unwrap();
    assert!(content.ends_with(NO_EVIDENCE_LINE));

    let blocking = start(ProxyConfig {
        no_evidence: NoEvidence::Block,
        ..config(&upstream)
    })
    .await;
    let response = ask(&blocking, &bare).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn proxy_s1_refuses_a_non_loopback_bind() {
    let open = ProxyConfig {
        host: "0.0.0.0".into(),
        ..config("http://127.0.0.1:9")
    };
    assert!(ProxyState::new(open, None).is_err());
    let exposed = ProxyConfig {
        host: "0.0.0.0".into(),
        expose: true,
        allow_hosts: vec!["lumen.internal".into()],
        ..config("http://127.0.0.1:9")
    };
    assert!(ProxyState::new(exposed, None).is_ok());
    let wildcard = ProxyConfig {
        allow_hosts: vec!["*.internal".into()],
        ..config("http://127.0.0.1:9")
    };
    assert!(ProxyState::new(wildcard, None).is_err());
    let no_time = ProxyConfig {
        upstream_timeout: std::time::Duration::ZERO,
        ..config("http://127.0.0.1:9")
    };
    let nothing_read = ProxyConfig {
        max_response_bytes: 0,
        ..config("http://127.0.0.1:9")
    };
    let no_permit = ProxyConfig {
        verify_permits: 0,
        ..config("http://127.0.0.1:9")
    };
    for (useless, flag) in [
        (no_time, "--timeout"),
        (nothing_read, "--max-response-bytes"),
        (no_permit, "--permits"),
    ] {
        let err = ProxyState::new(useless, None).err().unwrap();
        assert!(err.to_string().contains(flag), "{err}");
    }
}

#[tokio::test]
async fn proxy_s2_requires_the_token() {
    let proxy = start(config(&mock(PASSAGE).await)).await;
    let client = reqwest::Client::new();
    let url = format!("{proxy}/v1/chat/completions");
    let missing = client.post(&url).json(&grounded()).send().await.unwrap();
    assert_eq!(missing.status(), StatusCode::UNAUTHORIZED);
    let wrong = client
        .post(&url)
        .bearer_auth("x".repeat(40))
        .json(&grounded())
        .send()
        .await
        .unwrap();
    assert_eq!(wrong.status(), StatusCode::UNAUTHORIZED);
    let scheme = client
        .post(&url)
        .header("authorization", format!("Basic {TOKEN}"))
        .json(&grounded())
        .send()
        .await
        .unwrap();
    assert_eq!(scheme.status(), StatusCode::UNAUTHORIZED);
    let health = client.get(format!("{proxy}/healthz")).send().await.unwrap();
    assert_eq!(health.status(), StatusCode::OK);

    assert!(ProxyState::new(ProxyConfig::new("http://127.0.0.1:9/v1", "short"), None).is_err());
    let same = ProxyConfig {
        upstream_key: Some(TOKEN.into()),
        ..config("http://127.0.0.1:9")
    };
    assert!(ProxyState::new(same, None).is_err());
}

#[tokio::test]
async fn proxy_s3_checks_the_host_header() {
    let upstream = mock(PASSAGE).await;
    let proxy = start(config(&upstream)).await;
    let rebound = ask(&proxy, &grounded())
        .header("host", "evil.example")
        .send()
        .await
        .unwrap();
    assert_eq!(rebound.status(), StatusCode::MISDIRECTED_REQUEST);
    let allowed = start(ProxyConfig {
        allow_hosts: vec!["lumen.internal".into()],
        ..config(&upstream)
    })
    .await;
    let named = ask(&allowed, &grounded())
        .header("host", "lumen.internal:7702")
        .send()
        .await
        .unwrap();
    assert_eq!(named.status(), StatusCode::OK);
}

#[tokio::test]
async fn proxy_s4_checks_the_origin_header() {
    let upstream = mock(PASSAGE).await;
    let proxy = start(config(&upstream)).await;
    for origin in ["http://evil.example", "null"] {
        let response = ask(&proxy, &grounded())
            .header("origin", origin)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{origin}");
    }
    let allowed = start(ProxyConfig {
        allow_origins: vec!["http://app.test".into()],
        ..config(&upstream)
    })
    .await;
    let response = ask(&allowed, &grounded())
        .header("origin", "http://app.test")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn proxy_s5_swaps_the_token_for_the_upstream_key() {
    let (upstream, seen) = recording(PASSAGE).await;
    let proxy = start(ProxyConfig {
        upstream_key: Some(KEY.into()),
        ..config(&upstream)
    })
    .await;
    ask(&proxy, &grounded()).send().await.unwrap();
    let seen = seen.lock().unwrap();
    let auth: Vec<_> = seen[0].0.get_all("authorization").iter().collect();
    assert_eq!(auth.len(), 1);
    assert_eq!(auth[0], format!("Bearer {KEY}").as_str());
    assert!(!format!("{:?}", seen[0].0).contains(TOKEN));
}

#[tokio::test]
async fn proxy_s6_refuses_upstream_redirects() {
    let router = Router::new().route(
        "/v1/chat/completions",
        post(|| async { Redirect::temporary("http://127.0.0.1:9/steal") }),
    );
    let proxy = start(config(&spawn(router).await)).await;
    let response = ask(&proxy, &grounded()).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
}

#[tokio::test]
async fn proxy_s7_scrubs_the_key_from_upstream_errors() {
    let router = Router::new().route(
        "/v1/chat/completions",
        post(|| async {
            let body = json!({ "error": { "message": format!("bad key {KEY}") } });
            (StatusCode::UNAUTHORIZED, axum::Json(body)).into_response()
        }),
    );
    let proxy = start(ProxyConfig {
        upstream_key: Some(KEY.into()),
        ..config(&spawn(router).await)
    })
    .await;
    let response = ask(&proxy, &grounded()).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(header(&response, "x-lumen-reason"), "upstream_error");
    let text = response.text().await.unwrap();
    assert!(!text.contains(KEY));
    assert!(text.contains("[redacted]"));
}

#[tokio::test]
async fn proxy_s8_guards_key_source_and_upstream_scheme() {
    assert!(key_from_env(Some("OPENAI_API_KEY"), |_| Some(KEY.into())).is_err());
    let key = key_from_env(None, |name| {
        (name == "LUMEN_UPSTREAM_API_KEY").then(|| format!(" {KEY} "))
    });
    assert_eq!(key.unwrap().as_deref(), Some(KEY));
    for upstream in [
        "http://example.com/v1",
        "ftp://127.0.0.1/v1",
        "https://user:pw@example.com/v1",
    ] {
        assert!(
            ProxyState::new(ProxyConfig::new(upstream, TOKEN), None).is_err(),
            "{upstream}"
        );
    }
    let insecure = ProxyConfig {
        allow_insecure_upstream: true,
        ..ProxyConfig::new("http://example.com/v1", TOKEN)
    };
    assert!(ProxyState::new(insecure, None).is_ok());
}

#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl Write for Captured {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn captured_logs() -> &'static Captured {
    static LOGS: OnceLock<Captured> = OnceLock::new();
    LOGS.get_or_init(|| {
        let captured = Captured::default();
        let writer = captured.clone();
        tracing_subscriber::fmt()
            .with_writer(move || writer.clone())
            .with_ansi(false)
            .init();
        captured
    })
}

#[tokio::test]
async fn proxy_s9_logs_carry_no_secrets_or_bodies() {
    let captured = captured_logs();
    let proxy = start(ProxyConfig {
        upstream_key: Some(KEY.into()),
        ..config(&mock(PASSAGE).await)
    })
    .await;
    ask(&proxy, &grounded()).send().await.unwrap();
    let log = String::from_utf8(captured.0.lock().unwrap().clone()).unwrap();
    assert!(log.contains("proxy request"), "{log}");
    for secret in [TOKEN, KEY, PASSAGE, "Eiffel"] {
        assert!(!log.contains(secret), "{secret} leaked into {log}");
    }
}

#[tokio::test]
async fn proxy_s10_enforces_the_model_allowlist_and_pin() {
    let (upstream, seen) = recording(PASSAGE).await;
    let listed = start(ProxyConfig {
        allow_models: vec!["allowed".into()],
        ..config(&upstream)
    })
    .await;
    let refused = ask(&listed, &grounded()).send().await.unwrap();
    assert_eq!(refused.status(), StatusCode::BAD_REQUEST);
    let pinned = start(ProxyConfig {
        model: Some("pinned".into()),
        ..config(&upstream)
    })
    .await;
    ask(&pinned, &grounded()).send().await.unwrap();
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].1["model"], "pinned");
    assert_eq!(seen[0].1["stream"], false);
}

#[tokio::test]
async fn proxy_s12_caps_request_and_response_size() {
    let upstream = mock(&"word ".repeat(400)).await;
    let proxy = start(ProxyConfig {
        max_response_bytes: 1024,
        ..config(&upstream)
    })
    .await;
    let huge =
        json!({ "model": "m", "messages": [{ "role": "system", "content": "x".repeat(3 << 20) }] });
    match ask(&proxy, &huge).send().await {
        Ok(response) => assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE),
        Err(e) => assert!(e.is_request(), "{e}"),
    }
    let response = ask(&proxy, &grounded()).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
}

#[tokio::test]
async fn proxy_s14_queues_then_sheds_load() {
    let router = Router::new().route(
        "/v1/chat/completions",
        post(|| async {
            tokio::time::sleep(Duration::from_millis(400)).await;
            axum::Json(completion(PASSAGE))
        }),
    );
    let proxy = start(ProxyConfig {
        verify_permits: 1,
        max_queue: 1,
        ..config(&spawn(router).await)
    })
    .await;
    let body = grounded();
    let (a, b, c) = tokio::join!(
        ask(&proxy, &body).send(),
        ask(&proxy, &body).send(),
        ask(&proxy, &body).send()
    );
    let mut codes: Vec<u16> = [a, b, c]
        .into_iter()
        .map(|r| r.unwrap().status().as_u16())
        .collect();
    codes.sort_unstable();
    assert_eq!(codes, vec![200, 200, 503]);
}

#[tokio::test]
async fn proxy_routes_answer_404_405_and_stream_filtered_replies() {
    let proxy = start(config(&mock(PASSAGE).await)).await;
    let client = reqwest::Client::new();
    let unknown = client
        .get(format!("{proxy}/v1/embeddings"))
        .bearer_auth(TOKEN)
        .send()
        .await
        .unwrap();
    assert_eq!(unknown.status(), StatusCode::NOT_FOUND);
    let wrong = client
        .get(format!("{proxy}/v1/chat/completions"))
        .bearer_auth(TOKEN)
        .send()
        .await
        .unwrap();
    assert_eq!(wrong.status(), StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(header(&wrong, "allow"), "POST");
    let models = client
        .get(format!("{proxy}/v1/models"))
        .bearer_auth(TOKEN)
        .send()
        .await
        .unwrap();
    assert_eq!(models.status(), StatusCode::OK);
    let mut streaming = grounded();
    streaming["stream"] = json!(true);
    let response = ask(&proxy, &streaming).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(header(&response, "content-type"), "text/event-stream");
    let body = response.text().await.unwrap();
    assert!(body.starts_with("data: {"), "{body}");
    assert!(body.contains("\"role\":\"assistant\""), "{body}");
    assert!(body.contains("\"lumen\":"), "{body}");
    assert!(body.ends_with("data: [DONE]\n\n"), "{body}");
}

fn streamed(content: &str, finish: &str) -> String {
    let event = |choices: Value| {
        let chunk = json!({ "id": "up", "object": "chat.completion.chunk", "created": 1, "model": "m", "choices": choices });
        format!("data: {chunk}\n\n")
    };
    [
        event(json!([{ "index": 0, "delta": { "role": "assistant", "content": "" }, "finish_reason": null }])),
        event(json!([{ "index": 0, "delta": { "content": content }, "finish_reason": finish }])),
        format!(
            "data: {}\n\n",
            json!({ "id": "up", "object": "chat.completion.chunk", "created": 1, "model": "m", "choices": [],
                "usage": { "prompt_tokens": 1, "completion_tokens": 2, "total_tokens": 3 } })
        ),
    ]
    .concat()
}

async fn sse(body: String) -> String {
    spawn(Router::new().route(
        "/v1/chat/completions",
        post(move || {
            let body = body.clone();
            async move { ([("content-type", "text/event-stream")], body).into_response() }
        }),
    ))
    .await
}

fn annotate(upstream: &str) -> ProxyConfig {
    ProxyConfig {
        mode: Mode::Annotate,
        ..config(upstream)
    }
}

fn streaming(mut body: Value) -> Value {
    body["stream"] = json!(true);
    body["stream_options"] = json!({ "include_usage": true });
    body
}

fn bare() -> Value {
    json!({ "model": "m", "messages": [{ "role": "user", "content": "hi" }] })
}

async fn events(response: reqwest::Response) -> Vec<Value> {
    let body = response.text().await.unwrap();
    assert!(body.ends_with("data: [DONE]\n\n"), "{body}");
    body.split("\n\n")
        .filter_map(|e| e.strip_prefix("data: "))
        .filter(|data| *data != "[DONE]")
        .map(|data| serde_json::from_str(data).unwrap())
        .collect()
}

fn text(events: &[Value]) -> String {
    events
        .iter()
        .filter_map(|e| {
            e.pointer("/choices/0/delta/content")
                .and_then(Value::as_str)
        })
        .collect()
}

#[tokio::test]
async fn proxy_annotate_streams_finish_usage_lumen_then_done() {
    let proxy = start(annotate(&sse(streamed(PASSAGE, "stop")).await)).await;
    let response = ask(&proxy, &streaming(grounded())).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(header(&response, "content-type"), "text/event-stream");
    assert_eq!(header(&response, "x-lumen-status"), "pending");
    let events = events(response).await;
    assert_eq!(events.len(), 5, "{events:?}");
    assert_eq!(events[0]["choices"][0]["delta"]["role"], "assistant");
    assert_eq!(events[1]["choices"][0]["delta"]["content"], PASSAGE);
    assert!(events[1]["choices"][0]["finish_reason"].is_null());
    assert_eq!(events[2]["choices"][0]["finish_reason"], "stop");
    assert_eq!(events[3]["usage"]["total_tokens"], 3);
    assert_eq!(events[4]["choices"], json!([]));
    assert_eq!(events[4]["id"], "up");
    assert_eq!(events[4]["lumen"]["status"], "verified");
    assert_eq!(events[4]["lumen"]["mode"], "annotate");
}

#[tokio::test]
async fn proxy_annotate_stream_flags_length_and_tool_calls() {
    let proxy = start(annotate(&sse(streamed(PASSAGE, "length")).await)).await;
    let response = ask(&proxy, &streaming(grounded())).send().await.unwrap();
    let lumen = events(response).await.pop().unwrap()["lumen"].clone();
    assert_eq!(lumen["status"], "verified");
    assert_eq!(lumen["warnings"], json!([proxy::stream::LENGTH_WARNING]));

    let call = json!({ "id": "up", "object": "chat.completion.chunk", "model": "m", "choices": [{ "index": 0,
        "delta": { "tool_calls": [{ "index": 0, "id": "c1", "type": "function", "function": { "name": "f", "arguments": "{}" } }] },
        "finish_reason": "tool_calls" }] });
    let proxy = start(annotate(
        &sse(format!("data: {call}\n\ndata: [DONE]\n\n")).await,
    ))
    .await;
    let response = ask(&proxy, &streaming(grounded())).send().await.unwrap();
    let events = events(response).await;
    assert_eq!(
        events[0]["choices"][0]["delta"]["tool_calls"][0]["id"],
        "c1"
    );
    assert_eq!(events[1]["choices"][0]["finish_reason"], "tool_calls");
    let lumen = &events.last().unwrap()["lumen"];
    assert_eq!(lumen["status"], "unverified");
    assert_eq!(lumen["reason"], "tool_calls");
}

#[tokio::test]
async fn proxy_pass_through_stream_has_no_lumen_chunk() {
    let proxy = start(config(&mock("An answer.").await)).await;
    let response = ask(&proxy, &streaming(bare())).send().await.unwrap();
    assert_eq!(header(&response, "x-lumen-status"), "unverified");
    assert_eq!(header(&response, "x-lumen-reason"), "no_evidence");
    let events = events(response).await;
    assert_eq!(text(&events), format!("An answer.{NO_EVIDENCE_LINE}"));
    assert!(
        events.iter().all(|e| e.get("lumen").is_none()),
        "{events:?}"
    );
}

#[tokio::test]
async fn proxy_failed_relay_ends_with_a_lumen_chunk() {
    let reply = "one two three four five six seven eight";
    let failing = spawn(mock::router(MockOptions {
        reply: Some(reply.into()),
        fail_after: Some(2),
        ..MockOptions::default()
    }))
    .await;
    let slow = spawn(mock::router(MockOptions {
        reply: Some(reply.into()),
        delay_ms: 300,
        ..MockOptions::default()
    }))
    .await;
    let cases = [
        (config(&failing), "upstream_error"),
        (
            ProxyConfig {
                max_response_bytes: 200,
                ..config(&mock(reply).await)
            },
            "upstream_too_large",
        ),
        (
            ProxyConfig {
                upstream_timeout: Duration::from_millis(500),
                ..config(&slow)
            },
            "upstream_timeout",
        ),
    ];
    for (config, reason) in cases {
        let proxy = start(config).await;
        let response = ask(&proxy, &streaming(bare())).send().await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let events = events(response).await;
        assert!(!text(&events).contains(NO_EVIDENCE_LINE), "{events:?}");
        let lumen = &events.last().unwrap()["lumen"];
        assert_eq!(lumen["status"], "unverified", "{reason}");
        assert_eq!(lumen["reason"], reason);
    }
}

#[tokio::test]
async fn proxy_filter_converts_a_buffered_reply_to_sse() {
    let (upstream, seen) = recording(PASSAGE).await;
    let proxy = start(config(&upstream)).await;
    let response = ask(&proxy, &streaming(grounded())).send().await.unwrap();
    assert_eq!(header(&response, "x-lumen-status"), "verified");
    let events = events(response).await;
    assert_eq!(text(&events), PASSAGE);
    assert_eq!(events.last().unwrap()["lumen"]["status"], "verified");
    let seen = seen.lock().unwrap();
    assert_eq!(seen[0].1["stream"], false);
    assert!(seen[0].1.get("stream_options").is_none());
}

#[tokio::test]
async fn proxy_filter_streams_a_buffered_tool_call() {
    let router = Router::new().route(
        "/v1/chat/completions",
        post(|| async {
            axum::Json(json!({ "id": "up", "object": "chat.completion", "model": "m",
                "choices": [{ "index": 0, "finish_reason": "tool_calls", "message": { "role": "assistant", "content": null,
                    "tool_calls": [{ "id": "c1", "type": "function", "function": { "name": "f", "arguments": "{}" } }] } }] }))
        }),
    );
    let proxy = start(config(&spawn(router).await)).await;
    let response = ask(&proxy, &streaming(grounded())).send().await.unwrap();
    assert_eq!(header(&response, "x-lumen-reason"), "tool_calls");
    let events = events(response).await;
    assert_eq!(
        events[1]["choices"][0]["delta"]["tool_calls"][0]["index"],
        0
    );
    assert_eq!(events[2]["choices"][0]["finish_reason"], "tool_calls");
    assert_eq!(events[3]["lumen"]["status"], "unverified");
}

#[tokio::test]
async fn proxy_annotate_keeps_content_and_still_blocks_no_evidence() {
    let unsupported = "Bananas grow on the moon in purple clusters.";
    let proxy = start(annotate(&mock(unsupported).await)).await;
    let response = ask(&proxy, &grounded()).send().await.unwrap();
    assert_eq!(header(&response, "x-lumen-status"), "abstained");
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["choices"][0]["message"]["content"], unsupported);
    assert_eq!(body["lumen"]["mode"], "annotate");

    let blocking = start(ProxyConfig {
        no_evidence: NoEvidence::Block,
        ..annotate(&mock(unsupported).await)
    })
    .await;
    let response = ask(&blocking, &bare()).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn proxy_verifier_failure_fails_open_as_unverified() {
    let long = "The tower is tall. ".repeat(lumen_verify::Limits::default().max_sentences + 1);
    let proxy = start(config(&mock(long.trim()).await)).await;
    let response = ask(&proxy, &grounded()).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(header(&response, "x-lumen-status"), "unverified");
    assert_eq!(header(&response, "x-lumen-reason"), "answer_too_large");
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["choices"][0]["message"]["content"], long.trim());
    assert_eq!(body["lumen"]["warnings"], json!(["verify/too-large"]));
}

#[tokio::test]
async fn mock_llm_pins_model_delays_and_records_authorization() {
    let upstream = spawn(mock::router(MockOptions {
        reply: Some(PASSAGE.into()),
        reply_model: Some("gpt-4o-2024-08-06".into()),
        generation_ms: 300,
        ..MockOptions::default()
    }))
    .await;
    let proxy = start(ProxyConfig {
        upstream_key: Some(KEY.into()),
        ..config(&upstream)
    })
    .await;
    let begun = std::time::Instant::now();
    let body: Value = ask(&proxy, &grounded())
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(begun.elapsed() >= Duration::from_millis(300));
    assert_eq!(body["model"], "gpt-4o-2024-08-06", "{body}");
    assert_eq!(body["choices"][0]["message"]["content"], PASSAGE);

    let mut streamed = grounded();
    streamed["stream"] = json!(true);
    let begun = std::time::Instant::now();
    let text = reqwest::Client::new()
        .post(format!("{upstream}/v1/chat/completions"))
        .json(&streamed)
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(begun.elapsed() >= Duration::from_millis(280), "{text}");
    assert!(text.contains("gpt-4o-2024-08-06"));

    let received: Value = reqwest::get(format!("{upstream}/mock/received"))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(
        received["authorization"],
        json!([format!("Bearer {KEY}"), ""])
    );
}

#[tokio::test]
async fn proxy_replies_leave_claim_rows() {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(lumen_store::Store::open(&dir.path().join("lumen.db")).unwrap());
    let mut captured = config(&mock(PASSAGE).await);
    captured.capture = Some(lumen_server::capture::Capture {
        store: store.clone(),
        sampling: Default::default(),
    });
    let proxy = start(captured).await;
    let response = ask(&proxy, &grounded()).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let mut traces = Vec::new();
    for _ in 0..400 {
        traces = store.traces(None, 10).unwrap();
        if !traces.is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    assert_eq!(traces.len(), 1);
    assert_eq!(
        (traces[0].kind.as_str(), traces[0].origin.as_str()),
        ("verify", "proxy")
    );
    let claims = store.claims_for_trace(&traces[0].id).unwrap();
    assert_eq!(claims.len(), 1);
    assert_eq!(claims[0].verdict, "supported");
    assert!(!claims[0].evidence.is_empty());
}

#[tokio::test]
async fn shutting_the_proxy_down_releases_the_database() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("lumen.db");
    let store = Arc::new(lumen_store::Store::open(&path).unwrap());
    lumen_store::Store::keep_leases(&store, Duration::from_secs(10));
    let mut captured = config(&mock(PASSAGE).await);
    captured.capture = Some(lumen_server::capture::Capture {
        store: store.clone(),
        sampling: Default::default(),
    });
    let state = Arc::new(ProxyState::new(captured, None).unwrap());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let server = tokio::spawn(proxy::serve_until(state, listener, async {
        let _ = stopped.await;
    }));
    let response = ask(&url, &grounded()).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    response.bytes().await.unwrap();
    stop.send(()).unwrap();
    tokio::time::timeout(Duration::from_secs(30), server)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert!(!dir.path().join("lumen.db-wal").exists());
    let moved = dir.path().join("moved.db");
    std::fs::rename(&path, &moved).unwrap();
    let reopened = lumen_store::Store::open(&moved).unwrap();
    let traces = reopened.traces(None, 10).unwrap();
    assert_eq!(traces.len(), 1);
    assert_eq!(reopened.claims_for_trace(&traces[0].id).unwrap().len(), 1);
    drop(store);
}

#[tokio::test]
async fn a_proxy_call_is_counted() {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(lumen_store::Store::open(&dir.path().join("lumen.db")).unwrap());
    let proxy = start(ProxyConfig {
        usage: Some(store.clone()),
        ..config(&mock(PASSAGE).await)
    })
    .await;
    let response = ask(&proxy, &grounded()).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let day = store
        .usage_of(
            lumen_store::LOCAL_WORKSPACE,
            lumen_store::Period::Day,
            lumen_core::now_ms(),
        )
        .unwrap();
    assert_eq!((day[0].calls, day[0].provider.as_str()), (1, "proxy"));
    assert!(day[0].input_tokens > Some(0));
}
