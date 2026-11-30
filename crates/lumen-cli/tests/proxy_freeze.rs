use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::routing::post;
use lumen_server::proxy::{self, Mode, ProxyConfig, ProxyState};
use lumen_verify::format::PassageInput;
use lumen_verify::{Checker, Limits, Request};
use serde_json::{Value, json};
use tokio::net::TcpListener;

const BACKEND: &str = "nli-deberta-v3-xsmall";
const TOKEN: &str = "0123456789abcdef0123456789abcdef-freeze";

fn frozen() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../python/runs/verdicts/fit.requests.jsonl")
}

async fn spawn(router: Router) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    format!("http://{addr}")
}

async fn checker() -> Checker {
    let root = lumen_models::models_dir();
    let (verifier, sha256) = lumen_models::open_verifier(BACKEND, &root).await.unwrap();
    Checker::new(verifier, sha256)
}

fn verdicts(report: &Value) -> Vec<(String, String)> {
    report["sentences"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            let score = s["score"].as_f64().unwrap();
            (s["verdict"].to_string(), format!("{score:.3}"))
        })
        .collect()
}

fn prompt(request: &Request) -> String {
    let passages: Vec<&str> = request
        .passages
        .iter()
        .map(|p| match p {
            PassageInput::Text(text) => text.as_str(),
            PassageInput::Passage(p) => p.text.as_str(),
        })
        .collect();
    format!(
        "<sources>\n{}\n</sources>\n\n{}",
        passages.join("\n\n"),
        request.question.clone().unwrap_or_default()
    )
}

#[tokio::test]
#[ignore = "needs the nli-deberta-v3-xsmall weights and the frozen fit requests"]
async fn freeze_case_through_proxy() {
    let input = std::fs::read_to_string(frozen()).expect("frozen fit requests");
    let requests: Vec<Request> = input
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let answer = Arc::new(Mutex::new(String::new()));
    let reply = answer.clone();
    let upstream = spawn(Router::new().route(
        "/v1/chat/completions",
        post(move || {
            let content = reply.lock().unwrap().clone();
            async move {
                axum::Json(json!({ "id": "frozen", "object": "chat.completion", "model": "m",
                    "choices": [{ "index": 0, "message": { "role": "assistant", "content": content }, "finish_reason": "stop" }] }))
            }
        }),
    ))
    .await;
    let mut config = ProxyConfig::new(format!("{upstream}/v1"), TOKEN);
    config.mode = Mode::Annotate;
    let state = Arc::new(ProxyState::new(config, Some(checker().await)).unwrap());
    let proxy = spawn(proxy::router(state)).await;
    let direct = checker().await;
    let client = reqwest::Client::new();
    let limits = Limits::default();
    let mut differ = Vec::new();
    for request in &requests {
        let expected = verdicts(
            &serde_json::to_value(direct.check(request, &limits).unwrap().report).unwrap(),
        );
        *answer.lock().unwrap() = request.answer.clone();
        let body: Value = client
            .post(format!("{proxy}/v1/chat/completions"))
            .bearer_auth(TOKEN)
            .json(&json!({ "model": "m", "messages": [{ "role": "user", "content": prompt(request) }] }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let seen = verdicts(&body["lumen"]["report"]);
        if seen != expected {
            differ.push(request.id.clone());
        }
    }
    println!(
        "{} of {} frozen fit cases give different verdicts through the proxy",
        differ.len(),
        requests.len()
    );
    assert!(differ.is_empty(), "{differ:?}");
}
