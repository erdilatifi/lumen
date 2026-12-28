use std::path::Path;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use lumen_core::config::PipelineConfig;
use lumen_core::types::{Collection, DocKind, LlmPolicy, SourceDoc, Verdict};
use lumen_llm::{ProviderConfig, ProviderKind};
use lumen_server::mock::MockOptions;
use lumen_server::{Engine, ServerConfig};
use lumen_store::{LOCAL_WORKSPACE, Support};
use serde_json::{Value, json};
use tower::ServiceExt;

const DOCS: &[(&str, &str)] = &[
    (
        "ownership.md",
        "# Ownership\n\nOwnership is a set of rules that govern how a Rust program manages memory. Each value in Rust has an owner. There can only be one owner at a time. When the owner goes out of scope, the value will be dropped.\n\n## Moves\n\nAssigning a heap value to another variable moves it. After a move the original variable is no longer valid.",
    ),
    (
        "büro.md",
        "# Büro 🏠\n\n- The **main office** opens at 8 in the morning.\n- Visitors sign in at the [front desk](desk.md) before they enter.\n- The `archive` room is closed on Fridays.\n\n## Parcels 📦\n\nParcels for the office leave\nat noon every working day. Heavy parcels need a signature from the front desk.\n",
    ),
    (
        "prices.md",
        "# Prices\n\n| Plan | Price |\n| --- | --- |\n| Basic plan | 10 euros per month |\n| Team plan | 25 euros per month |\n\nThe basic plan includes two seats. The team plan includes ten seats and priority support.\n",
    ),
];

const QUESTIONS: &[&str] = &[
    "What happens when the owner goes out of scope?",
    "What is ownership in Rust?",
    "What does assigning a heap value to another variable do?",
    "When does the main office open?",
    "Where do visitors sign in before they enter?",
    "When is the archive room closed?",
    "When do parcels for the office leave?",
    "What do heavy parcels need?",
    "What does the basic plan include?",
    "What does the team plan include?",
];

async fn engine(dir: &Path) -> (Arc<Engine>, Collection) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base_url = format!("http://{}/v1", listener.local_addr().unwrap());
    let app = lumen_server::mock::router(MockOptions::default());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let mut pipeline = PipelineConfig {
        embedder: "hash-256".into(),
        ..PipelineConfig::default()
    };
    pipeline.verify.model = "lexical".into();
    pipeline.rerank.model = "lexical".into();
    let engine = Engine::new(ServerConfig {
        data_dir: dir.to_path_buf(),
        configs_dir: Path::new(env!("CARGO_MANIFEST_DIR")).join("../../configs"),
        models_dir: dir.join("models"),
        web_dir: None,
        pipeline,
        providers: vec![ProviderConfig {
            name: "mock".into(),
            base_url,
            model: "lumen-mock".into(),
            api_key_env: None,
            local: Some(true),
            max_concurrency: 4,
            timeout_secs: 10,
            kind: ProviderKind::Openai,
            api_version: None,
            named_only: false,
        }],
        vector_backend: "flat".into(),
        qdrant_url: None,
        require_auth: false,
        rate_per_minute: 60_000,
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
    for (uri, text) in DOCS {
        write(&engine, &collection, uri, text).await;
    }
    (engine, collection)
}

async fn write(engine: &Arc<Engine>, collection: &Collection, uri: &str, text: &str) {
    let doc = SourceDoc {
        uri: uri.into(),
        title: uri.into(),
        kind: DocKind::Markdown,
        language: None,
        text: text.into(),
    };
    let pipeline = engine.pipeline(None).unwrap();
    engine
        .ingest(collection, vec![doc].into(), &pipeline, |_, _| {})
        .await
        .unwrap();
}

async fn ask(engine: &Arc<Engine>, question: &str) -> String {
    let request = Request::builder()
        .method("POST")
        .uri("/v1/query")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({ "collection": "docs", "query": question, "stream": true }).to_string(),
        ))
        .unwrap();
    let response = lumen_server::api::router(engine.clone())
        .oneshot(request)
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(response.into_body(), 64 << 20)
        .await
        .unwrap();
    let id = String::from_utf8_lossy(&bytes)
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l.strip_prefix("data:")?.trim()).ok())
        .find_map(|e| e["trace_id"].as_str().map(String::from))
        .unwrap();
    for _ in 0..400 {
        if engine.store.trace(&id).unwrap().is_some() {
            return id;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    panic!("answer {id} was not stored within 10 s");
}

#[tokio::test]
async fn every_supported_sentence_of_a_real_answer_is_linked_and_follows_its_document() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, collection) = engine(dir.path()).await;
    let store = &engine.store;
    let mut linked = Vec::new();
    for question in QUESTIONS {
        let id = ask(&engine, question).await;
        let trace = store.trace(&id).unwrap().unwrap();
        let claims = store.claims_for_trace(&id).unwrap();
        assert_eq!(claims.len(), trace.claims.len());
        for claim in claims {
            let shown = trace
                .claims
                .iter()
                .find(|c| c.sentence_index == claim.sentence_index)
                .unwrap();
            let places: Vec<_> = store
                .claim_places(LOCAL_WORKSPACE, &claim.id)
                .unwrap()
                .into_iter()
                .map(|p| (p.document_id, p.revision, p.start, p.end))
                .collect();
            let support = store.support(LOCAL_WORKSPACE, &claim.id).unwrap();
            if shown.verdict != Verdict::Supported {
                assert_eq!((support, places.len()), (Support::Unknown, 0), "{shown:?}");
                continue;
            }
            assert_eq!(support, Support::Supported, "{question} {shown:?}");
            let mut json: Vec<_> = shown
                .evidence
                .iter()
                .map(|e| (e.document_id.clone(), e.revision, e.start, e.end))
                .collect();
            json.sort();
            json.dedup();
            assert_eq!(places, json);
            linked.push(claim.id);
        }
    }
    assert!(linked.len() >= QUESTIONS.len() / 2, "{}", linked.len());

    for (uri, _) in DOCS {
        write(
            &engine,
            &collection,
            uri,
            "# Empty\n\nNothing is left here.\n",
        )
        .await;
    }
    for claim in linked {
        assert_eq!(
            store.support(LOCAL_WORKSPACE, &claim).unwrap(),
            Support::NeedsCheck
        );
    }
}

#[tokio::test]
async fn a_started_server_links_the_answers_of_an_older_version() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, _) = engine(dir.path()).await;
    let store = &engine.store;
    let id = ask(&engine, QUESTIONS[0]).await;
    let trace = store.trace(&id).unwrap().unwrap();
    let claims = store.claims_for_trace(&id).unwrap();
    store.forget_trace(&id, 1).unwrap();
    store.insert_trace(&trace).unwrap();
    store.insert_claims(&claims).unwrap();
    let support = || store.support(LOCAL_WORKSPACE, &claims[0].id).unwrap();
    assert_eq!(support(), Support::Unknown);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let server = tokio::spawn(lumen_server::api::serve(
        engine.clone(),
        listener,
        std::future::pending(),
    ));
    for _ in 0..400 {
        if support() == Support::Supported {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    server.abort();
    assert_eq!(support(), Support::Supported);
}
