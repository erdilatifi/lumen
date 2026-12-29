use std::path::PathBuf;
use std::sync::Arc;

use axum::body::Body;
use axum::http::Request;
use lumen_core::config::PipelineConfig;
use lumen_core::types::{DocKind, LlmPolicy, SourceDoc};
use lumen_llm::{ProviderConfig, ProviderKind};
use lumen_server::mock::MockOptions;
use lumen_server::{Engine, ServerConfig};
use serde_json::{Value, json};
use tower::ServiceExt;

const DOCS: &[(&str, &str)] = &[
    (
        "ownership.md",
        "# Ownership\n\nOwnership is a set of rules that govern how a Rust program manages memory. Each value in Rust has an owner. There can only be one owner at a time. When the owner goes out of scope, the value will be dropped.",
    ),
    (
        "borrowing.md",
        "# References and Borrowing\n\nA reference lets you refer to a value without taking ownership of it. At any given time, you can have either one mutable reference or any number of immutable references. References must always be valid.",
    ),
    (
        "lifetimes.md",
        "# Lifetimes\n\nLifetimes ensure that references are valid as long as we need them to be. Every reference in Rust has a lifetime, which is the scope for which that reference is valid. Lifetime annotations describe the relationships of the lifetimes of multiple references.",
    ),
];

const SUPPORTED: &str = "Lifetimes ensure that references are valid as long as we need them to be [S1]. Every reference in Rust has a lifetime, which is the scope for which that reference is valid [S1].";
const FABRICATED: &str = "Lifetimes were introduced in 1850 by the Royal Society [S1].";
const QUESTION: &str =
    "Do lifetimes ensure that references are valid as long as we need them to be?";

async fn engine(reply: &str, dir: &std::path::Path) -> Arc<Engine> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = lumen_server::mock::router(MockOptions {
        reply: Some(reply.into()),
        ..Default::default()
    });
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let mut pipeline = PipelineConfig {
        embedder: "hash-256".into(),
        ..PipelineConfig::default()
    };
    pipeline.verify.model = "lexical".into();
    pipeline.rerank.model = "lexical".into();
    let engine = Engine::new(ServerConfig {
        data_dir: dir.to_path_buf(),
        configs_dir: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../configs"),
        models_dir: dir.join("models"),
        web_dir: None,
        pipeline,
        providers: vec![ProviderConfig {
            name: "mock".into(),
            base_url: format!("http://{addr}/v1"),
            model: "lumen-mock".into(),
            api_key_env: None,
            local: Some(true),
            max_concurrency: 4,
            timeout_secs: 10,
            kind: ProviderKind::Openai,
            api_version: None,
            named_only: false,
            openai_effort: Default::default(),
            openai_address: None,
        }],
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
    })
    .unwrap();
    let collection = engine
        .store
        .create_collection("docs", LlmPolicy::LocalOnly)
        .unwrap();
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

fn scrub(value: &mut Value) {
    match value {
        Value::Object(map) => {
            map.retain(|k, _| {
                !(k == "timings"
                    || k == "created_at"
                    || k == "pk"
                    || k == "id"
                    || k.ends_with("_id")
                    || k.ends_with("_ids")
                    || k.ends_with("_ms"))
            });
            map.values_mut().for_each(scrub);
        }
        Value::Array(items) => items.iter_mut().for_each(scrub),
        _ => {}
    }
}

async fn run(reply: &str) -> Value {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(reply, dir.path()).await;
    let app = lumen_server::api::router(engine.clone());
    let request = Request::builder()
        .method("POST")
        .uri("/v1/query")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({ "collection": "docs", "query": QUESTION, "stream": false }).to_string(),
        ))
        .unwrap();
    let response = app.oneshot(request).await.unwrap();
    let bytes = axum::body::to_bytes(response.into_body(), 64 << 20)
        .await
        .unwrap();
    let events: Vec<Value> = serde_json::from_slice(&bytes).unwrap();
    let id = events
        .iter()
        .find(|e| e["type"] == "done")
        .and_then(|e| e["trace_id"].as_str())
        .unwrap()
        .to_string();
    let mut trace = None;
    for _ in 0..400 {
        if let Some(found) = engine.store.trace(&id).unwrap() {
            trace = Some(found);
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    let mut trace = serde_json::to_value(trace.expect("trace written")).unwrap();
    scrub(&mut trace);
    let is = |e: &Value, kinds: &[&str]| kinds.contains(&e["type"].as_str().unwrap_or_default());
    let mut checks: Vec<Value> = events
        .iter()
        .filter(|e| is(e, &["claim_check"]))
        .cloned()
        .collect();
    checks.sort_by_key(|e| e["sentence_index"].as_u64());
    let mut shaped = json!({
        "stream": events.iter().filter(|e| is(e, &["token", "citation"])).cloned().collect::<Vec<_>>(),
        "claim_checks": checks,
        "other": events.iter().filter(|e| !is(e, &["token", "citation", "claim_check"])).cloned().collect::<Vec<_>>(),
        "trace": trace,
    });
    scrub(&mut shaped);
    shaped
}

#[tokio::test(flavor = "multi_thread")]
async fn answers_with_repair_unset_match_the_events_recorded_before_repair_existed() {
    let observed = json!({
        "partly_wrong": run(&format!("{SUPPORTED} {FABRICATED}")).await,
        "abstained": run(&format!("{FABRICATED} The Royal Society renamed lifetimes to scopes in 1851 [S1].")).await,
        "supported": run(SUPPORTED).await,
    });
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/repair_off.json");
    if let Ok(target) = std::env::var("LUMEN_WRITE_GOLDEN") {
        std::fs::write(target, serde_json::to_string_pretty(&observed).unwrap()).unwrap();
        return;
    }
    let expected: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(observed, expected);
}
