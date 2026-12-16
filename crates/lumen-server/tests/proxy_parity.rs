use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::http::StatusCode;
use axum::routing::post;
use lumen_core::config::PipelineConfig;
use lumen_core::types::{DocKind, LlmPolicy, SourceDoc};
use lumen_server::capture::Capture;
use lumen_server::proxy::retrieval::Retrieval;
use lumen_server::proxy::{self, Mode, ProxyConfig, ProxyState};
use lumen_server::{Engine, ServerConfig};
use serde_json::{Value, json};
use tokio::net::TcpListener;

type Seen = Arc<Mutex<Vec<Value>>>;
const TOKEN: &str = "0123456789abcdef0123456789abcdef-test";
const DOCS: &[(&str, &str)] = &[
    (
        "deploys.md",
        "# Deploys\n\nDeploys run every weekday at 10:00 UTC from the main branch.\nA deploy is paused when the error budget for the week is spent.\nRollbacks use the previous release tag and take about five minutes.\n",
    ),
    (
        "oncall.md",
        "# On-call\n\nThe on-call rotation changes every Monday at 09:00 UTC.\nPages go to the primary first and to the secondary after fifteen minutes.\n",
    ),
];
async fn spawn(router: Router) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    format!("http://{addr}")
}

fn completion(content: &str) -> Value {
    json!({ "id": "up", "object": "chat.completion", "model": "m",
        "choices": [{ "index": 0, "message": { "role": "assistant", "content": content }, "finish_reason": "stop" }] })
}

async fn upstream(reply: &'static str, delay: Duration) -> (String, Seen) {
    let seen: Seen = Arc::default();
    let log = seen.clone();
    let router = Router::new().route(
        "/v1/chat/completions",
        post(move |axum::Json(body): axum::Json<Value>| {
            let log = log.clone();
            async move {
                log.lock().unwrap().push(body);
                tokio::time::sleep(delay).await;
                axum::Json(completion(reply))
            }
        }),
    );
    (spawn(router).await, seen)
}

async fn engine(dir: &Path, policy: LlmPolicy) -> Arc<Engine> {
    let mut pipeline = PipelineConfig {
        embedder: "hash-256".into(),
        ..PipelineConfig::default()
    };
    pipeline.verify.model = "lexical".into();
    pipeline.rerank.model = "lexical".into();
    let config = ServerConfig {
        data_dir: dir.to_path_buf(),
        configs_dir: Path::new(env!("CARGO_MANIFEST_DIR")).join("../../configs"),
        models_dir: dir.join("models"),
        web_dir: None,
        pipeline,
        providers: Vec::new(),
        vector_backend: "flat".into(),
        qdrant_url: None,
        require_auth: false,
        rate_per_minute: 6000,
        latency_budget_ms: 20_000,
        no_llm: false,
        verify_open: false,
        verify_limits: lumen_verify::Limits::default(),
        glossary: Default::default(),
        sampling: Default::default(),
        capture_verify: true,
        retention_days: 90,
        review: Default::default(),
        consolidation: Default::default(),
    };
    let engine = Engine::new(config).unwrap();
    let collection = engine.store.create_collection("docs", policy).unwrap();
    let docs: Vec<SourceDoc> = DOCS
        .iter()
        .map(|(uri, text)| SourceDoc {
            uri: (*uri).into(),
            title: (*uri).into(),
            kind: DocKind::Markdown,
            language: None,
            text: (*text).into(),
        })
        .collect();
    let pipeline = engine.pipeline(None).unwrap();
    engine
        .ingest(&collection, docs.into(), &pipeline, |_, _| {})
        .await
        .unwrap();
    engine
}

fn config(upstream: &str, engine: &Arc<Engine>) -> ProxyConfig {
    ProxyConfig {
        engine: Some(engine.clone()),
        capture: Some(Capture {
            store: engine.store.clone(),
            sampling: engine.config.sampling,
        }),
        retrieval: Retrieval {
            collections: vec!["docs".into()],
            ..Retrieval::default()
        },
        ..ProxyConfig::new(format!("{upstream}/v1"), TOKEN)
    }
}

async fn start(config: ProxyConfig) -> String {
    let state = Arc::new(ProxyState::new(config, None).unwrap());
    spawn(proxy::router(state)).await
}

#[tokio::test]
async fn retrieval_scores_and_verdicts_are_the_same_on_every_os() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path(), LlmPolicy::LocalOnly).await;
    let reply = "Deploys run every weekday at 10:00 UTC from the main branch.";
    let (up, _) = upstream(reply, Duration::ZERO).await;
    let proxy = start(ProxyConfig {
        mode: Mode::Annotate,
        ..config(&up, &engine)
    })
    .await;
    let collection = engine.collection("docs").unwrap();
    let floor = engine.calibration_for(&collection.id).retrieval_floor;
    eprintln!("PARITY os={} floor={floor:?}", std::env::consts::OS);
    assert!((floor - 0.35).abs() < 1e-6, "retrieval floor {floor}");
    for (text, top, status) in [
        ("When do deploys run?", 0.29632688_f32, "unverified"),
        (
            "When do deploys run every weekday from the main branch?",
            0.55528384,
            "abstained",
        ),
    ] {
        let found = engine
            .retrieve(&lumen_server::retrieve::RetrieveRequest {
                collection: collection.id.clone(),
                query: text.into(),
                ..Default::default()
            })
            .await
            .unwrap();
        let hits: Vec<String> = found
            .hits
            .iter()
            .map(|h| {
                format!(
                    "{}:{:?}:{:?}",
                    h.document_title, h.fused_score, h.rerank_score
                )
            })
            .collect();
        eprintln!(
            "PARITY os={} q={text:?} top_score={:?} hits={hits:?} sources={:?}",
            std::env::consts::OS,
            found.signals.top_score,
            found
                .sources
                .iter()
                .map(|s| (s.document_id.len(), s.start, s.end, s.text.len(), s.score))
                .collect::<Vec<_>>()
        );
        assert!(
            (found.signals.top_score - top).abs() < 1e-4,
            "{text}: top score {} on {}",
            found.signals.top_score,
            std::env::consts::OS
        );
        assert_eq!(found.hits[0].document_title, "deploys.md");
        let response = post_json(&proxy, "/v1/chat/completions", &question(text))
            .send()
            .await
            .unwrap();
        let body: Value = response.json().await.unwrap();
        let sentences: Vec<String> = body["lumen"]["report"]["sentences"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|s| format!("{}:{}:{}", s["verdict"], s["reasons"], s["score"]))
                    .collect()
            })
            .unwrap_or_default();
        eprintln!(
            "PARITY os={} q={text:?} status={} reason={} sentences={sentences:?}",
            std::env::consts::OS,
            body["lumen"]["status"],
            body["lumen"]["reason"]
        );
        assert_eq!(
            body["lumen"]["status"],
            status,
            "{text}: {body} on {}",
            std::env::consts::OS
        );
    }
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    sorted[((sorted.len() as f64 * p).ceil() as usize).clamp(1, sorted.len()) - 1]
}

#[tokio::test]
#[ignore = "measurement: cargo test --release -p lumen-server --test proxy_parity -- --ignored --nocapture"]
async fn writing_the_trace_before_replying_costs_this_much() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path(), LlmPolicy::LocalOnly).await;
    let reply = "The Eiffel Tower is 330 metres tall.";
    let (up, _) = upstream(reply, Duration::ZERO).await;
    let plain = ProxyConfig {
        engine: None,
        retrieval: Retrieval::default(),
        capture: None,
        ..config(&up, &engine)
    };
    let traced = ProxyConfig {
        engine: None,
        retrieval: Retrieval::default(),
        ..config(&up, &engine)
    };
    let off = start(plain).await;
    let on = start(traced).await;
    let body = json!({ "model": "m", "messages": [
        { "role": "system", "content": "The Eiffel Tower is 330 metres tall and stands in Paris." },
        { "role": "user", "content": "How tall is the Eiffel Tower?" }
    ] });
    let mut times = [Vec::new(), Vec::new()];
    for round in 0..230 {
        for (i, url) in [&off, &on].into_iter().enumerate() {
            let start = std::time::Instant::now();
            let response = post_json(url, "/v1/chat/completions", &body)
                .send()
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            response.bytes().await.unwrap();
            if round >= 30 {
                times[i].push(start.elapsed().as_secs_f64() * 1000.0);
            }
        }
    }
    for t in &mut times {
        t.sort_by(f64::total_cmp);
    }
    eprintln!(
        "LATENCY os={} n={} no_trace p50={:.2} p95={:.2} ms; trace_before_reply p50={:.2} p95={:.2} ms; added p50={:.2} p95={:.2} ms",
        std::env::consts::OS,
        times[0].len(),
        percentile(&times[0], 0.5),
        percentile(&times[0], 0.95),
        percentile(&times[1], 0.5),
        percentile(&times[1], 0.95),
        percentile(&times[1], 0.5) - percentile(&times[0], 0.5),
        percentile(&times[1], 0.95) - percentile(&times[0], 0.95),
    );
}

fn question(text: &str) -> Value {
    json!({ "model": "m", "messages": [{ "role": "user", "content": text }] })
}

fn post_json(proxy: &str, path: &str, body: &Value) -> reqwest::RequestBuilder {
    reqwest::Client::new()
        .post(format!("{proxy}{path}"))
        .bearer_auth(TOKEN)
        .json(body)
}
