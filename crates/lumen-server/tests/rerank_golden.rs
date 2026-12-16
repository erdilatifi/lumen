use std::sync::Arc;

use lumen_core::config::PipelineConfig;
use lumen_core::types::{DocKind, LlmPolicy, SourceDoc};
use lumen_server::retrieve::RetrieveRequest;
use lumen_server::{Engine, ServerConfig};
use serde_json::{Value, json};

const DOCS: &[(&str, &str)] = &[
    (
        "ownership.md",
        "# Ownership\n\nOwnership is a set of rules that govern how a Rust program manages memory. Each value in Rust has an owner. There can only be one owner at a time. When the owner goes out of scope, the value will be dropped.\n\n## Moves\n\nAssigning a heap value to another variable moves it. After a move the original variable is no longer valid.",
    ),
    (
        "borrowing.md",
        "# References and Borrowing\n\nA reference lets you refer to a value without taking ownership of it. At any given time, you can have either one mutable reference or any number of immutable references. References must always be valid.\n\n## Error E0499\n\nThe compiler reports E0499 when a value is borrowed as mutable more than once at a time.",
    ),
    (
        "lifetimes.md",
        "# Lifetimes\n\nLifetimes ensure that references are valid as long as we need them to be. Every reference in Rust has a lifetime, which is the scope for which that reference is valid. Lifetime annotations describe the relationships of the lifetimes of multiple references.",
    ),
];

const QUERIES: &[&str] = &[
    "What is ownership in Rust?",
    "How many mutable references can a value have?",
    "What does error E0499 mean?",
    "lifetime of a reference and the owner of a value",
];

async fn engine(dir: &std::path::Path) -> Arc<Engine> {
    let mut pipeline = PipelineConfig {
        embedder: "hash-256".into(),
        ..PipelineConfig::default()
    };
    pipeline.verify.model = "lexical".into();
    pipeline.rerank.model = "lexical".into();
    let configs_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../configs");
    let engine = Engine::new(ServerConfig {
        data_dir: dir.to_path_buf(),
        configs_dir,
        models_dir: dir.join("models"),
        web_dir: None,
        pipeline,
        providers: Vec::new(),
        vector_backend: "flat".into(),
        qdrant_url: None,
        require_auth: false,
        rate_per_minute: 6000,
        latency_budget_ms: 20_000,
        no_llm: true,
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

async fn snapshot(engine: &Arc<Engine>) -> Value {
    let mut out = Vec::new();
    for query in QUERIES {
        for rerank in [true, false] {
            let r = engine
                .retrieve(&RetrieveRequest {
                    collection: "docs".into(),
                    query: (*query).into(),
                    rerank: Some(rerank),
                    ..RetrieveRequest::default()
                })
                .await
                .unwrap();
            let hits: Vec<Value> = r
                .hits
                .iter()
                .map(|h| {
                    json!([
                        h.document_uri,
                        h.chunk.start,
                        h.chunk.end,
                        h.dense_score,
                        h.keyword_score,
                        h.fused_score,
                        h.rerank_score,
                        h.fused_rank,
                        h.rank,
                        h.in_context,
                    ])
                })
                .collect();
            let sources: Vec<Value> = r
                .sources
                .iter()
                .map(|s| json!([s.tag, s.start, s.end, s.score, s.tokens, s.text]))
                .collect();
            out.push(json!({
                "query": query,
                "rerank": rerank,
                "hits": hits,
                "sources": sources,
                "signals": [r.signals.top_score, r.signals.gap],
                "stale": r.stale,
            }));
        }
    }
    Value::Array(out)
}

fn golden() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/retrieval.json")
}

#[tokio::test(flavor = "multi_thread")]
async fn retrieval_without_a_champion_reranker_matches_the_recorded_output() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let now = serde_json::to_string_pretty(&snapshot(&engine).await).unwrap() + "\n";
    if std::env::var_os("LUMEN_WRITE_GOLDEN").is_some() {
        std::fs::create_dir_all(golden().parent().unwrap()).unwrap();
        std::fs::write(golden(), &now).unwrap();
    }
    let recorded = std::fs::read_to_string(golden()).unwrap();
    assert_eq!(now, recorded.replace("\r\n", "\n"));
}
