use std::sync::Arc;

use axum::Router;
use axum::http::StatusCode;
use lumen_server::mock::{self, MockOptions};
use lumen_server::proxy::{self, ProxyConfig, ProxyState};
use serde_json::{Value, json};
use tokio::net::{TcpListener, TcpSocket};

const TOKEN: &str = "0123456789abcdef0123456789abcdef-test";
const REPLY: &str = "one two three four five six seven eight";

async fn spawn(router: Router) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    format!("http://{addr}")
}

async fn upstream(options: MockOptions) -> String {
    spawn(mock::router(MockOptions {
        reply: Some(REPLY.into()),
        ..options
    }))
    .await
}

fn config(upstream: &str) -> ProxyConfig {
    ProxyConfig::new(format!("{upstream}/v1"), TOKEN)
}

async fn start(config: ProxyConfig) -> String {
    let state = Arc::new(ProxyState::new(config, None).unwrap());
    spawn(proxy::router(state)).await
}

fn body(stream: bool) -> Value {
    json!({ "model": "m", "stream": stream, "messages": [{ "role": "user", "content": "hi" }] })
}

async fn send(proxy: &str, token: &str, stream: bool) -> reqwest::Response {
    reqwest::Client::new()
        .post(format!("{proxy}/v1/chat/completions"))
        .bearer_auth(token)
        .json(&body(stream))
        .send()
        .await
        .unwrap()
}

async fn problem(response: reqwest::Response, status: StatusCode) -> String {
    assert_eq!(response.status(), status);
    let problem: Value = response.json().await.unwrap();
    problem["detail"].as_str().unwrap().to_string()
}

async fn lumen(response: reqwest::Response) -> Value {
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.text().await.unwrap();
    assert!(body.ends_with("data: [DONE]\n\n"), "{body}");
    body.split("\n\n")
        .filter_map(|e| e.strip_prefix("data: "))
        .filter(|data| *data != "[DONE]")
        .map(|data| serde_json::from_str::<Value>(data).unwrap())
        .filter_map(|event| event.get("lumen").cloned())
        .last()
        .unwrap()
}

fn actionable(message: &str, cause: &str, setting: &str, anchor: &str) {
    assert!(
        message.contains(cause),
        "cause '{cause}' missing: {message}"
    );
    assert!(
        message.contains(setting),
        "setting '{setting}' missing: {message}"
    );
    let fix = format!("{}#{anchor}", lumen_core::TROUBLESHOOTING);
    assert!(message.contains(&fix), "fix '{fix}' missing: {message}");
}

fn warned(lumen: &Value, cause: &str, setting: &str, anchor: &str) {
    let warnings: Vec<&str> = lumen["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let found = warnings.iter().find(|w| w.contains(cause));
    let warning = found.unwrap_or_else(|| panic!("no warning with '{cause}': {warnings:?}"));
    actionable(warning, cause, setting, anchor);
}

fn refused() -> (TcpSocket, String) {
    let held = TcpSocket::new_v4().unwrap();
    held.bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let url = format!("http://{}", held.local_addr().unwrap());
    (held, url)
}

#[tokio::test]
async fn no_network_names_the_upstream_flag() {
    let (_held, url) = refused();
    let proxy = start(config(&url)).await;
    let detail = problem(send(&proxy, TOKEN, false).await, StatusCode::BAD_GATEWAY).await;
    actionable(
        &detail,
        "cannot connect",
        "--upstream",
        "upstream-unreachable",
    );
}

#[tokio::test]
async fn stream_cut_before_done_is_unverified_and_explained() {
    let cut = upstream(MockOptions {
        drop_after: Some(3),
        ..MockOptions::default()
    })
    .await;
    let lumen = lumen(send(&start(config(&cut)).await, TOKEN, true).await).await;
    assert_eq!(lumen["status"], "unverified");
    assert_eq!(lumen["reason"], "upstream_cut");
    warned(&lumen, "ended before [DONE]", "retry", "stream-cut");
}

#[tokio::test]
async fn stream_error_event_is_unverified_and_explained() {
    let failing = upstream(MockOptions {
        fail_after: Some(2),
        ..MockOptions::default()
    })
    .await;
    let lumen = lumen(send(&start(config(&failing)).await, TOKEN, true).await).await;
    assert_eq!(lumen["status"], "unverified");
    assert_eq!(lumen["reason"], "upstream_error");
    warned(&lumen, "error or unreadable event", "retry", "stream-cut");
}

#[tokio::test]
async fn memory_pressure_on_a_large_reply_names_the_limit() {
    let config = ProxyConfig {
        max_response_bytes: 100,
        ..config(&upstream(MockOptions::default()).await)
    };
    let proxy = start(config).await;
    let lumen = lumen(send(&proxy, TOKEN, true).await).await;
    assert_eq!(lumen["reason"], "upstream_too_large");
    warned(
        &lumen,
        "larger than 100 bytes",
        "--max-response-bytes",
        "memory-pressure",
    );
    let detail = problem(send(&proxy, TOKEN, false).await, StatusCode::BAD_GATEWAY).await;
    actionable(
        &detail,
        "larger than 100 bytes",
        "--max-response-bytes",
        "memory-pressure",
    );
}

#[tokio::test]
async fn memory_pressure_on_full_slots_names_permits_and_queue() {
    let slow = upstream(MockOptions {
        delay_ms: 400,
        ..MockOptions::default()
    })
    .await;
    let config = ProxyConfig {
        verify_permits: 1,
        max_queue: 0,
        ..config(&slow)
    };
    let proxy = start(config).await;
    let held = send(&proxy, TOKEN, true).await;
    let busy = send(&proxy, TOKEN, true).await;
    assert_eq!(busy.headers()["retry-after"], "1");
    let detail = problem(busy, StatusCode::SERVICE_UNAVAILABLE).await;
    actionable(&detail, "admission slot", "--permits", "memory-pressure");
    assert!(detail.contains("--queue"), "{detail}");
    drop(held);
}

#[tokio::test]
async fn wrong_token_names_where_the_token_lives() {
    let proxy = start(config(&upstream(MockOptions::default()).await)).await;
    let detail = problem(send(&proxy, "wrong", false).await, StatusCode::UNAUTHORIZED).await;
    actionable(
        &detail,
        "wrong proxy token",
        "LUMEN_PROXY_TOKEN",
        "wrong-token",
    );
    assert!(detail.contains("proxy.token"), "{detail}");
}
