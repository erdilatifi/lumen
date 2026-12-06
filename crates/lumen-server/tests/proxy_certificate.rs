use std::sync::Arc;

use axum::Router;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::post;
use lumen_certify::{CertificateFile, Enforcer, Preset, Trial};
use lumen_server::proxy::error::ProxyError;
use lumen_server::proxy::{self, Mode, OnModelMismatch, ProxyConfig, ProxyState};
use serde_json::{Value, json};
use tokio::net::TcpListener;

const TOKEN: &str = "0123456789abcdef0123456789abcdef-test";
const PASSAGE: &str = "The Eiffel Tower is 330 metres tall.";
const NOISE: &str = "Bananas grow on the moon in purple clusters.";

async fn spawn(router: Router) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    format!("http://{addr}")
}

fn certificate(generator: Option<&str>) -> CertificateFile {
    let dir = tempfile::tempdir().unwrap();
    let trial = Trial {
        preset: Preset::named("certified").unwrap(),
        answers: 1000,
        unsupported: 0.0,
        misses: [0.0, 0.0],
        seed: 11,
    };
    lumen_certify::run_trial(dir.path(), &trial).unwrap();
    let mut file = CertificateFile::load(&dir.path().join("certificate.json")).unwrap();
    file.binding.assurance = Some("exact".into());
    file.generator = generator.map(String::from);
    file.certificate_sha256 = file.digest();
    file
}

fn enforcer(generator: Option<&str>) -> Enforcer {
    let file = certificate(generator);
    let binding = file.binding.clone();
    Enforcer::new(file, &binding).unwrap()
}

async fn upstream(model: &'static str, content: String, stream: bool) -> String {
    spawn(Router::new().route(
        "/v1/chat/completions",
        post(move || {
            let content = content.clone();
            async move {
                if stream {
                    let chunk = |choices: Value| {
                        let chunk = json!({ "id": "up", "object": "chat.completion.chunk", "created": 1, "model": model, "choices": choices });
                        format!("data: {chunk}\n\n")
                    };
                    let body = [
                        chunk(json!([{ "index": 0, "delta": { "role": "assistant", "content": content }, "finish_reason": null }])),
                        chunk(json!([{ "index": 0, "delta": {}, "finish_reason": "stop" }])),
                        "data: [DONE]\n\n".to_string(),
                    ]
                    .concat();
                    ([("content-type", "text/event-stream")], body).into_response()
                } else {
                    axum::Json(json!({ "id": "up", "object": "chat.completion", "model": model,
                        "choices": [{ "index": 0, "message": { "role": "assistant", "content": content }, "finish_reason": "stop" }] }))
                    .into_response()
                }
            }
        }),
    ))
    .await
}

fn certified(upstream: &str, generator: &str) -> ProxyConfig {
    ProxyConfig {
        model: Some(generator.into()),
        assurance: Some("exact".into()),
        enforcer: Some(enforcer(Some(generator))),
        ..ProxyConfig::new(format!("{upstream}/v1"), TOKEN)
    }
}

async fn start(config: ProxyConfig) -> String {
    let state = Arc::new(ProxyState::new(config, None).unwrap());
    spawn(proxy::router(state)).await
}

fn refusal(config: ProxyConfig) -> String {
    match ProxyState::new(config, None) {
        Err(ProxyError::Certificate(e)) => e.to_string(),
        Err(e) => panic!("expected a certificate refusal, got {e}"),
        Ok(_) => panic!("expected a certificate refusal"),
    }
}

fn question(stream: bool) -> Value {
    json!({ "model": "m", "stream": stream, "messages": [
        { "role": "system", "content": PASSAGE },
        { "role": "user", "content": "How tall is the Eiffel Tower?" }
    ] })
}

async fn ask(proxy: &str, stream: bool) -> reqwest::Response {
    reqwest::Client::new()
        .post(format!("{proxy}/v1/chat/completions"))
        .bearer_auth(TOKEN)
        .json(&question(stream))
        .send()
        .await
        .unwrap()
}

async fn events(response: reqwest::Response) -> (String, Value) {
    let body = response.text().await.unwrap();
    assert!(body.ends_with("data: [DONE]\n\n"), "{body}");
    let events: Vec<Value> = body
        .split("\n\n")
        .filter_map(|e| e.strip_prefix("data: "))
        .filter(|data| *data != "[DONE]")
        .map(|data| serde_json::from_str(data).unwrap())
        .collect();
    let text = events
        .iter()
        .filter_map(|e| {
            e.pointer("/choices/0/delta/content")
                .and_then(Value::as_str)
        })
        .collect();
    let lumen = events.iter().find_map(|e| e.get("lumen").cloned()).unwrap();
    (text, lumen)
}

fn warned(lumen: &Value, needle: &str) -> bool {
    lumen["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .any(|w| w.as_str().unwrap().contains(needle))
}

#[test]
fn certificate_without_generator_round_trips() {
    let file = certificate(None);
    let text = serde_json::to_string(&file).unwrap();
    assert!(!text.contains("generator"), "{text}");
    let back: CertificateFile = serde_json::from_str(&text).unwrap();
    assert_eq!(back.digest(), file.certificate_sha256);
    let pinned = certificate(Some("m"));
    assert_ne!(pinned.certificate_sha256, file.certificate_sha256);
}

#[test]
fn refuses_certificate_without_generator() {
    let config = ProxyConfig {
        model: Some("m".into()),
        assurance: Some("exact".into()),
        enforcer: Some(enforcer(None)),
        ..ProxyConfig::new("http://127.0.0.1:9/v1", TOKEN)
    };
    assert!(refusal(config).contains("--generator"));
}

#[test]
fn refuses_model_pin_that_differs() {
    let unpinned = ProxyConfig {
        model: None,
        ..certified("http://127.0.0.1:9", "m")
    };
    assert!(refusal(unpinned).contains("--model"));
    let other = ProxyConfig {
        model: Some("other".into()),
        ..certified("http://127.0.0.1:9", "m")
    };
    assert!(refusal(other).contains("other"));
}

#[test]
fn refuses_assurance_the_certificate_does_not_cover() {
    let standard = ProxyConfig {
        assurance: None,
        ..certified("http://127.0.0.1:9", "m")
    };
    assert!(matches!(
        ProxyState::new(standard, None),
        Err(ProxyError::Certificate(
            lumen_certify::CertifyError::Stale { .. }
        ))
    ));
}

#[tokio::test]
async fn certified_release_uses_threshold() {
    let answer = format!("{PASSAGE} {NOISE}");
    let proxy = start(certified(&upstream("m", answer, false).await, "m")).await;
    let response = ask(&proxy, false).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["choices"][0]["message"]["content"], PASSAGE);
    assert_eq!(body["lumen"]["status"], "verified");
    let info = &body["lumen"]["report"]["certificate"];
    assert_eq!(info["released"], true, "{info}");
    assert!(info["threshold"].as_f64().is_some(), "{info}");
}

#[tokio::test]
async fn pinned_model_replaces_request_model_with_a_warning() {
    let proxy = start(certified(
        &upstream("m2", PASSAGE.into(), false).await,
        "m2",
    ))
    .await;
    let body: Value = ask(&proxy, false).await.json().await.unwrap();
    assert!(
        warned(
            &body["lumen"],
            "request model m was replaced by the pinned model m2"
        ),
        "{body}"
    );
}

#[tokio::test]
async fn model_mismatch_is_provisional_and_visible() {
    let answer = format!("{PASSAGE} {NOISE}");
    let proxy = start(certified(
        &upstream("other", answer.clone(), false).await,
        "m",
    ))
    .await;
    let response = ask(&proxy, false).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body: Value = response.json().await.unwrap();
    let content = body["choices"][0]["message"]["content"].as_str().unwrap();
    assert!(content.starts_with(PASSAGE), "{content}");
    assert!(content.contains("[lumen: provisional, answered by other, the certificate covers m]"));
    assert_eq!(body["lumen"]["status"], "provisional");
    assert_eq!(body["lumen"]["report"]["certificate"]["released"], false);
    assert!(warned(&body["lumen"], "release is provisional"), "{body}");

    let annotate = ProxyConfig {
        mode: Mode::Annotate,
        ..certified(&upstream("other", answer.clone(), false).await, "m")
    };
    let body: Value = ask(&start(annotate).await, false)
        .await
        .json()
        .await
        .unwrap();
    let content = body["choices"][0]["message"]["content"].as_str().unwrap();
    assert!(content.starts_with(&answer), "{content}");
    assert!(content.ends_with("the certificate covers m]"), "{content}");
    assert_eq!(body["lumen"]["status"], "provisional");

    let live = ProxyConfig {
        mode: Mode::Annotate,
        ..certified(&upstream("other", answer, true).await, "m")
    };
    let (text, lumen) = events(ask(&start(live).await, true).await).await;
    assert!(text.ends_with("the certificate covers m]"), "{text}");
    assert_eq!(lumen["status"], "provisional");
    assert!(warned(&lumen, "release is provisional"), "{lumen}");
}

#[tokio::test]
async fn model_mismatch_blocks_when_asked() {
    let block = |upstream: &str| ProxyConfig {
        on_model_mismatch: OnModelMismatch::Block,
        ..certified(upstream, "m")
    };
    let proxy = start(block(&upstream("other", PASSAGE.into(), false).await)).await;
    let response = ask(&proxy, false).await;
    assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
    let problem: Value = response.json().await.unwrap();
    assert!(
        problem["type"]
            .as_str()
            .unwrap()
            .ends_with("proxy/model-mismatch"),
        "{problem}"
    );

    let live = ProxyConfig {
        mode: Mode::Annotate,
        ..block(&upstream("other", PASSAGE.into(), true).await)
    };
    let (_, lumen) = events(ask(&start(live).await, true).await).await;
    assert_eq!(lumen["status"], "provisional");
    assert!(
        warned(&lumen, "block requested but text was already streamed"),
        "{lumen}"
    );
}

#[tokio::test]
async fn alias_change_names_the_pin_and_the_fix() {
    let fix = format!("{}#alias-change", lumen_core::TROUBLESHOOTING);
    let proxy = start(certified(
        &upstream("other", PASSAGE.into(), false).await,
        "m",
    ))
    .await;
    let body: Value = ask(&proxy, false).await.json().await.unwrap();
    assert!(
        warned(&body["lumen"], "answered with model other"),
        "{body}"
    );
    assert!(warned(&body["lumen"], "--model"), "{body}");
    assert!(warned(&body["lumen"], &fix), "{body}");

    let block = ProxyConfig {
        on_model_mismatch: OnModelMismatch::Block,
        ..certified(&upstream("other", PASSAGE.into(), false).await, "m")
    };
    let problem: Value = ask(&start(block).await, false).await.json().await.unwrap();
    let detail = problem["detail"].as_str().unwrap();
    for needle in ["model other", "covers m", "--model", fix.as_str()] {
        assert!(detail.contains(needle), "{needle}: {detail}");
    }
}

#[tokio::test]
async fn uncertified_runs_at_any_assurance() {
    let config = ProxyConfig {
        assurance: Some("high".into()),
        ..ProxyConfig::new(
            format!("{}/v1", upstream("m", PASSAGE.into(), false).await),
            TOKEN,
        )
    };
    let body: Value = ask(&start(config).await, false).await.json().await.unwrap();
    assert!(body["lumen"]["report"]["certificate"].is_null(), "{body}");
}
