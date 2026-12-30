use std::sync::Arc;

use axum::body::{Body, BodyDataStream};
use axum::http::{Request, StatusCode};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use futures::StreamExt;
use lumen_core::config::PipelineConfig;
use lumen_core::events::AppEvent;
use lumen_core::types::{DocKind, IndexStatus, LlmPolicy, SourceDoc};
use lumen_ingest::Loaded;
use lumen_llm::{ProviderConfig, ProviderKind};
use lumen_server::access::Caller;
use lumen_server::api::guard::hash_key;
use lumen_server::mock::MockOptions;
use lumen_server::{Engine, ServerConfig};
use serde_json::{Value, json};
use tower::ServiceExt;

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

async fn mock_llm_with(options: MockOptions) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = lumen_server::mock::router(options);
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    format!("http://{addr}/v1")
}

async fn engine(dir: &std::path::Path) -> Arc<Engine> {
    engine_with(dir, |_| {}).await
}

async fn engine_with_mock(dir: &std::path::Path, options: MockOptions) -> Arc<Engine> {
    build_engine(dir, options, |_| {}).await
}

async fn engine_with(dir: &std::path::Path, tweak: impl FnOnce(&mut ServerConfig)) -> Arc<Engine> {
    build_engine(dir, MockOptions::default(), tweak).await
}

async fn build_engine(
    dir: &std::path::Path,
    options: MockOptions,
    tweak: impl FnOnce(&mut ServerConfig),
) -> Arc<Engine> {
    let mut pipeline = PipelineConfig {
        embedder: "hash-256".into(),
        ..PipelineConfig::default()
    };
    pipeline.verify.model = "lexical".into();
    pipeline.rerank.model = "lexical".into();
    let provider = ProviderConfig {
        name: "mock".into(),
        base_url: mock_llm_with(options).await,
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
    };
    let configs_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../configs");
    let mut config = ServerConfig {
        data_dir: dir.to_path_buf(),
        configs_dir,
        models_dir: dir.join("models"),
        web_dir: None,
        pipeline,
        providers: vec![provider],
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
    tweak(&mut config);
    let engine = Engine::new(config).unwrap();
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

async fn call(
    engine: &Arc<Engine>,
    method: &str,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Vec<u8>) {
    let app = lumen_server::api::router(engine.clone());
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .body(
            body.map(|b| Body::from(b.to_string()))
                .unwrap_or_else(Body::empty),
        )
        .unwrap();
    let response = app.oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 64 << 20)
        .await
        .unwrap();
    (status, bytes.to_vec())
}

async fn call_json(
    engine: &Arc<Engine>,
    method: &str,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let (status, bytes) = call(engine, method, uri, body).await;
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn trace_written(engine: &Engine, id: &str) {
    for _ in 0..400 {
        if engine.store.trace(id).unwrap().is_some() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    panic!("trace {id} was not written within 10 s");
}

fn sse_events(bytes: &[u8]) -> Vec<Value> {
    String::from_utf8_lossy(bytes)
        .lines()
        .filter_map(|l| l.strip_prefix("data:"))
        .filter_map(|d| serde_json::from_str(d.trim()).ok())
        .collect()
}

#[tokio::test]
async fn retrieve_returns_spans_that_match_the_document() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let (status, body) = call_json(
        &engine,
        "POST",
        "/v1/retrieve",
        Some(json!({ "collection": "docs", "query": "E0499 mutable borrow", "k": 3 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let hit = &body["hits"][0];
    assert_eq!(hit["document_uri"], "borrowing.md");
    let doc_id = hit["chunk"]["document_id"].as_str().unwrap();
    let (start, end) = (
        hit["chunk"]["start"].as_u64().unwrap(),
        hit["chunk"]["end"].as_u64().unwrap(),
    );
    let (_, source) = call_json(
        &engine,
        "GET",
        &format!("/v1/documents/{doc_id}/source?start={start}&end={end}&context=0"),
        None,
    )
    .await;
    assert_eq!(source["text"], hit["chunk"]["text"]);
}

#[tokio::test]
async fn query_streams_cited_and_checked_answer() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let (status, bytes) = call(&engine, "POST", "/v1/query", Some(json!({ "collection": "docs", "query": "What happens when the owner goes out of scope?", "stream": true }))).await;
    assert_eq!(status, StatusCode::OK);
    let events = sse_events(&bytes);
    let kinds: Vec<&str> = events.iter().filter_map(|e| e["type"].as_str()).collect();
    assert_eq!(kinds.first(), Some(&"retrieval"));
    assert_eq!(kinds.last(), Some(&"done"));
    assert!(kinds.contains(&"token"));
    assert!(kinds.contains(&"claim_check"), "{kinds:?}");
    let done = events.last().unwrap();
    assert_eq!(done["abstained"], false, "{done}");
    assert!(done["verified_answer"].is_string(), "{done}");
    assert!(
        done["generator"].as_str().unwrap().contains("mock"),
        "{done}"
    );
    let trace_id = done["trace_id"].as_str().unwrap();
    trace_written(&engine, trace_id).await;
    let (status, trace) = call_json(&engine, "GET", &format!("/v1/traces/{trace_id}"), None).await;
    assert_eq!(status, StatusCode::OK, "{trace}");
    assert!(!trace["claims"].as_array().unwrap().is_empty());
    let (status, prov) = call_json(
        &engine,
        "GET",
        &format!("/v1/traces/{trace_id}/provenance"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{prov}");
    let graph = prov["@graph"].as_array().unwrap();
    let answer = format!("lumen:trace/{trace_id}/answer");
    assert!(
        graph
            .iter()
            .any(|n| n["@id"] == answer.as_str() && n["prov:wasGeneratedBy"].is_object())
    );
    assert!(
        graph
            .iter()
            .any(|n| n["@id"].as_str().unwrap().contains("/revision/")
                && n["lumen:contentHash"].is_string())
    );
}

#[tokio::test]
async fn reingesting_unchanged_documents_skips_them_by_content_hash() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let collection = engine.store.collection("docs").unwrap().unwrap();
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
    let report = engine
        .ingest(&collection, docs.into(), &pipeline, |_, _| {})
        .await
        .unwrap();
    assert_eq!(report.unchanged, DOCS.len());
    assert_eq!((report.inserted, report.updated), (0, 0));
    assert_eq!((report.chunks, report.embedded), (0, 0));
}

#[tokio::test]
async fn off_topic_question_abstains() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let (_, bytes) = call(&engine, "POST", "/v1/query", Some(json!({ "collection": "docs", "query": "best sourdough hydration for a rye starter", "stream": true }))).await;
    let events = sse_events(&bytes);
    assert!(events.iter().any(|e| e["type"] == "abstain"), "{events:?}");
    assert!(!events.iter().any(|e| e["type"] == "token"));
}

#[tokio::test]
async fn a_specific_term_the_documents_never_mention_abstains() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let (_, bytes) = call(&engine, "POST", "/v1/query", Some(json!({ "collection": "docs", "query": "What happens when the owner of a tokio_uring buffer goes out of scope?", "stream": true }))).await;
    let events = sse_events(&bytes);
    let abstain = events
        .iter()
        .find(|e| e["type"] == "abstain")
        .expect("abstain event");
    assert_eq!(abstain["reason"], "unmentioned_term", "{abstain}");
    assert_eq!(
        abstain["message"],
        "The documents do not mention tokio_uring."
    );
    assert!(!events.iter().any(|e| e["type"] == "token"));
}

#[tokio::test]
async fn unknown_api_paths_are_problem_details_not_the_web_app() {
    let dir = tempfile::tempdir().unwrap();
    let web = tempfile::tempdir().unwrap();
    std::fs::write(web.path().join("index.html"), "<html>app</html>").unwrap();
    let web_dir = web.path().to_path_buf();
    let engine = engine_with(dir.path(), |c| c.web_dir = Some(web_dir)).await;
    let (status, body) = call_json(&engine, "GET", "/v1/nope", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["status"], 404);
    assert!(body["detail"].as_str().unwrap().contains("/v1/nope"));
    let (status, body) = call(&engine, "GET", "/corpus", None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(String::from_utf8(body).unwrap().contains("app"));
}

#[tokio::test]
async fn errors_are_problem_details() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let (status, body) = call_json(
        &engine,
        "POST",
        "/v1/retrieve",
        Some(json!({ "collection": "missing", "query": "x" })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["status"], 404);
    assert!(body["title"].is_string());
    let (status, _) = call_json(
        &engine,
        "POST",
        "/v1/retrieve",
        Some(json!({ "collection": "docs", "query": "x".repeat(5000) })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn malformed_bodies_are_problem_details() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    for (body, expected) in [
        ("not json", StatusCode::BAD_REQUEST),
        (r#"{"query": "x"}"#, StatusCode::UNPROCESSABLE_ENTITY),
    ] {
        let request = Request::post("/v1/query")
            .header("content-type", "application/json")
            .body(Body::from(body))
            .unwrap();
        let response = lumen_server::api::router(engine.clone())
            .oneshot(request)
            .await
            .unwrap();
        assert_eq!(response.status(), expected);
        assert_eq!(
            response.headers()["content-type"],
            "application/problem+json"
        );
        let bytes = axum::body::to_bytes(response.into_body(), 1 << 16)
            .await
            .unwrap();
        let problem: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(problem["status"], expected.as_u16());
        assert!(!problem["detail"].as_str().unwrap().is_empty());
    }
}

#[tokio::test]
async fn gold_spans_outside_their_document_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let (_, hits) = call_json(
        &engine,
        "POST",
        "/v1/retrieve",
        Some(json!({ "collection": "docs", "query": "E0499 mutable borrow", "k": 1 })),
    )
    .await;
    let doc_id = hits["hits"][0]["chunk"]["document_id"].as_str().unwrap();
    let (status, set) = call_json(
        &engine,
        "POST",
        "/v1/eval-sets",
        Some(json!({ "collection": "docs", "name": "bounds" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{set}");
    let cases = format!("/v1/eval-sets/{}/cases", set["id"].as_str().unwrap());
    let case = |start: u64, end: u64| json!([{ "question": "q", "gold_spans": [{ "document_id": doc_id, "start": start, "end": end }] }]);
    for (start, end) in [(20, 10), (0, 1_000_000), (u64::MAX, u64::MAX)] {
        let (status, body) = call_json(&engine, "PUT", &cases, Some(case(start, end))).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{start}..{end} {body}");
        assert!(
            body["detail"].as_str().unwrap().contains("gold span"),
            "{body}"
        );
    }
    let (status, body) = call_json(&engine, "PUT", &cases, Some(case(0, 10))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn mcp_tools_answer_with_spans() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let (_, init) = call_json(
        &engine,
        "POST",
        "/mcp",
        Some(json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {} })),
    )
    .await;
    assert_eq!(init["result"]["serverInfo"]["name"], "lumen");
    let (_, list) = call_json(
        &engine,
        "POST",
        "/mcp",
        Some(json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" })),
    )
    .await;
    assert_eq!(list["result"]["tools"].as_array().unwrap().len(), 7);
    let (_, found) = call_json(
        &engine,
        "POST",
        "/mcp",
        Some(json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "search_knowledge", "arguments": { "query": "lifetime annotations" } } })),
    )
    .await;
    let first = &found["result"]["structuredContent"]["results"][0];
    assert_eq!(first["uri"], "lifetimes.md");
    let (_, source) = call_json(
        &engine,
        "POST",
        "/mcp",
        Some(json!({ "jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": { "name": "get_source", "arguments": { "document_id": first["document_id"], "start": first["start"], "end": first["end"], "context": 0 } } })),
    )
    .await;
    assert_eq!(source["result"]["structuredContent"]["text"], first["text"]);
    let (status, _) = call(
        &engine,
        "POST",
        "/mcp",
        Some(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);
}

async fn mcp_tool(engine: &Arc<Engine>, name: &str, arguments: Value) -> Value {
    let (_, body) = call_json(
        engine,
        "POST",
        "/mcp",
        Some(json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": name, "arguments": arguments } })),
    )
    .await;
    body
}

#[tokio::test]
async fn mcp_indexes_a_folder_and_searches_it() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let notes = tempfile::tempdir().unwrap();
    std::fs::write(
        notes.path().join("deploy.md"),
        "# Deploying

Release builds are promoted from staging after the canary has run for thirty minutes without alerts.",
    )
    .unwrap();
    let indexed = mcp_tool(
        &engine,
        "index_source",
        json!({ "collection": "runbooks", "source": notes.path().to_str().unwrap(), "wait_seconds": 30 }),
    )
    .await;
    assert_eq!(indexed["result"]["isError"], false, "{indexed}");
    assert_eq!(
        indexed["result"]["structuredContent"]["status"],
        "succeeded"
    );
    let listed = mcp_tool(&engine, "list_collections", json!({})).await;
    let names: Vec<&str> = listed["result"]["structuredContent"]["collections"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert_eq!(names.len(), 2, "{listed}");
    assert!(names.contains(&"runbooks"));
    let found = mcp_tool(
        &engine,
        "search_knowledge",
        json!({ "query": "how long does the canary run", "collection": "runbooks", "k": 1 }),
    )
    .await;
    let results = found["result"]["structuredContent"]["results"]
        .as_array()
        .unwrap();
    assert_eq!(results.len(), 1);
    assert!(results[0]["uri"].as_str().unwrap().ends_with("deploy.md"));
    let job_id = indexed["result"]["structuredContent"]["id"]
        .as_str()
        .unwrap();
    let status = mcp_tool(&engine, "job_status", json!({ "job_id": job_id })).await;
    assert_eq!(status["result"]["structuredContent"]["status"], "succeeded");
}

#[tokio::test]
async fn mcp_index_source_returns_the_job_id_without_waiting() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let notes = tempfile::tempdir().unwrap();
    std::fs::write(notes.path().join("deploy.md"), "# Deploying").unwrap();
    let started = mcp_tool(
        &engine,
        "index_source",
        json!({ "collection": "runbooks", "source": notes.path().to_str().unwrap() }),
    )
    .await;
    assert_eq!(started["result"]["isError"], false, "{started}");
    let job = &started["result"]["structuredContent"];
    assert_ne!(job["status"], "succeeded", "{started}");
    let job_id = job["id"].as_str().unwrap();
    let text = started["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains(job_id), "{text}");
    let done = mcp_tool(
        &engine,
        "job_status",
        json!({ "job_id": job_id, "wait_seconds": 30 }),
    )
    .await;
    assert_eq!(done["result"]["structuredContent"]["status"], "succeeded");
}

#[tokio::test]
async fn mcp_index_source_refreshes_the_index_that_search_reads() {
    let dir = tempfile::tempdir().unwrap();
    let configs = dir.path().join("configs");
    std::fs::create_dir_all(configs.join("pipelines")).unwrap();
    std::fs::write(
        configs.join("pipelines/small.yaml"),
        "name: small
chunker:
  kind: recursive
  max_tokens: 64
  overlap_tokens: 8
embedder: hash-256
",
    )
    .unwrap();
    let engine = engine_with(dir.path(), |c| c.configs_dir = configs).await;
    let collection = engine
        .collection_or_create(&Caller::Owner, "runbooks")
        .unwrap();
    let small = engine.pipeline(Some("small")).unwrap();
    let first = engine
        .ingest(&collection, Default::default(), &small, |_, _| {})
        .await
        .unwrap();
    let notes = tempfile::tempdir().unwrap();
    std::fs::write(notes.path().join("deploy.md"), "# Deploying").unwrap();
    let done = mcp_tool(
        &engine,
        "index_source",
        json!({ "collection": "runbooks", "source": notes.path().to_str().unwrap(), "wait_seconds": 30 }),
    )
    .await;
    let message = done["result"]["structuredContent"]["message"]
        .as_str()
        .unwrap();
    let report: serde_json::Value = serde_json::from_str(message).unwrap();
    assert_eq!(report["index_id"], first.index_id.as_str(), "{done}");
}

#[tokio::test]
async fn mcp_errors_name_what_to_do_next() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let missing = mcp_tool(
        &engine,
        "search_knowledge",
        json!({ "query": "anything", "collection": "nope" }),
    )
    .await;
    assert_eq!(missing["result"]["isError"], true);
    let text = missing["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("Available collections: docs"), "{text}");
    let empty = mcp_tool(&engine, "search_knowledge", json!({ "query": " " })).await;
    assert_eq!(empty["result"]["isError"], true);
    let no_source = mcp_tool(&engine, "index_source", json!({ "collection": "x" })).await;
    assert_eq!(no_source["result"]["isError"], true);
    let folder = dir.path().to_str().unwrap();
    let bad_name = mcp_tool(
        &engine,
        "index_source",
        json!({ "collection": "no spaces", "source": folder }),
    )
    .await;
    let text = bad_name["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("collection name"), "{text}");
    let relative = mcp_tool(
        &engine,
        "index_source",
        json!({ "collection": "x", "source": "./docs" }),
    )
    .await;
    let text = relative["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("absolute path"), "{text}");
    let unknown = mcp_tool(&engine, "drop_tables", json!({})).await;
    assert_eq!(unknown["error"]["code"], -32602);
}

#[tokio::test]
async fn openai_compatible_chat() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let (status, body) = call_json(
        &engine,
        "POST",
        "/v1/chat/completions",
        Some(json!({ "model": "lumen/docs", "messages": [{ "role": "user", "content": "How many mutable references can exist at a time?" }] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let content = body["choices"][0]["message"]["content"].as_str().unwrap();
    assert!(content.contains("borrowing.md"), "{content}");
    assert!(body["lumen"]["trace_id"].is_string());
}

#[tokio::test]
async fn projection_binary_matches_chunk_count() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let (_, indexes) = call_json(&engine, "GET", "/v1/collections/docs/indexes", None).await;
    let index_id = indexes[0]["id"].as_str().unwrap();
    let (status, bytes) = call(
        &engine,
        "GET",
        &format!("/v1/indexes/{index_id}/projection"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(&bytes[..4], b"LMN2");
    let n = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
    assert_eq!(bytes.len(), 8 + n * (4 + 6 + 2 + 2 + 4 + 4));
    let ends = &bytes[8 + n * 18..];
    let first_start = u32::from_le_bytes(bytes[8 + n * 14..8 + n * 14 + 4].try_into().unwrap());
    let first_end = u32::from_le_bytes(ends[..4].try_into().unwrap());
    assert!(first_end > first_start);
    let (_, meta) = call_json(
        &engine,
        "GET",
        &format!("/v1/indexes/{index_id}/projection/meta"),
        None,
    )
    .await;
    assert_eq!(meta["count"].as_u64().unwrap() as usize, n, "{meta}");
}

#[tokio::test]
async fn auth_is_enforced_once_a_key_exists() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let key = key_in(&engine, "test", &["*"]);
    let (status, _) = call(&engine, "GET", "/v1/collections", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let app = lumen_server::api::router(engine.clone());
    let request = Request::get("/v1/collections")
        .header("authorization", format!("Bearer {key}"))
        .body(Body::empty())
        .unwrap();
    assert_eq!(app.oneshot(request).await.unwrap().status(), StatusCode::OK);
    let (status, _) = call(&engine, "GET", "/health", None).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn other_sites_and_rebound_hosts_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let app = lumen_server::api::router(engine);
    let status = |host: &'static str, origin: Option<&'static str>| {
        let app = app.clone();
        async move {
            let mut request = Request::get("/v1/collections").header("host", host);
            if let Some(origin) = origin {
                request = request.header("origin", origin);
            }
            app.oneshot(request.body(Body::empty()).unwrap())
                .await
                .unwrap()
                .status()
        }
    };
    assert_eq!(
        status("127.0.0.1:7700", Some("http://127.0.0.1:7700")).await,
        StatusCode::OK
    );
    assert_eq!(status("localhost:7700", None).await, StatusCode::OK);
    assert_eq!(
        status("127.0.0.1:7700", Some("https://evil.example")).await,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        status("evil.example:7700", None).await,
        StatusCode::FORBIDDEN
    );
}

#[tokio::test]
async fn rate_limit_answers_429_with_retry_after() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine_with(dir.path(), |c| c.rate_per_minute = 2).await;
    let app = lumen_server::api::router(engine);
    let mut statuses = Vec::new();
    let mut retry_after = None;
    for _ in 0..15 {
        let request = Request::get("/v1/collections").body(Body::empty()).unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        statuses.push(response.status());
        if response.status() == StatusCode::TOO_MANY_REQUESTS {
            retry_after = response.headers().get("retry-after").cloned();
        }
    }
    assert_eq!(statuses[0], StatusCode::OK);
    assert_eq!(
        statuses.last(),
        Some(&StatusCode::TOO_MANY_REQUESTS),
        "{statuses:?}"
    );
    let seconds: u64 = retry_after.unwrap().to_str().unwrap().parse().unwrap();
    assert!(seconds >= 1);
}

#[tokio::test]
async fn overload_is_shed_with_503_and_retry_after() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine_with(dir.path(), |c| c.latency_budget_ms = 2_000).await;
    engine.admission.record(&lumen_core::events::StageTimings {
        verify_ms: 400.0,
        total_ms: 500.0,
        ..Default::default()
    });
    let body = json!({ "collection": "docs", "query": "What is ownership?", "stream": false });
    let (status, _) = call(&engine, "POST", "/v1/query", Some(body.clone())).await;
    assert_eq!(status, StatusCode::OK);
    engine
        .metrics
        .in_flight
        .store(8, std::sync::atomic::Ordering::Relaxed);
    let request = Request::post("/v1/query")
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    let response = lumen_server::api::router(engine.clone())
        .oneshot(request)
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(
        response.headers()["content-type"],
        "application/problem+json"
    );
    let seconds: u64 = response.headers()["retry-after"]
        .to_str()
        .unwrap()
        .parse()
        .unwrap();
    assert!(seconds >= 1);
}

#[tokio::test]
async fn a_start_without_settings_says_no_model_is_connected() {
    let dir = tempfile::tempdir().unwrap();
    let stand_in = mock_llm_with(MockOptions::default()).await;
    let engine = engine_with(dir.path(), |c| {
        c.providers = ServerConfig::load(None).unwrap().providers;
        for provider in &mut c.providers {
            if provider.name == "mock" {
                provider.base_url = stand_in.clone();
                continue;
            }
            if provider.api_key_env.is_some() {
                provider.api_key_env = Some("LUMEN_TEST_UNSET_KEY".into());
            } else {
                provider.base_url = "http://127.0.0.1:9/v1".into();
            }
        }
    })
    .await;
    let question = "What happens when the owner goes out of scope?";
    for (path, body) in [
        (
            "/v1/query",
            json!({ "collection": "docs", "query": question }),
        ),
        (
            "/v1/query",
            json!({ "collection": "docs", "query": question, "stream": false }),
        ),
        (
            "/v1/chat/completions",
            json!({ "model": "lumen/docs", "messages": [{ "role": "user", "content": question }] }),
        ),
    ] {
        let (status, problem) = call_json(&engine, "POST", path, Some(body)).await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{path}: {problem}");
        assert_eq!(problem["type"], "/problems/no-model-connected", "{problem}");
        assert!(
            problem["detail"]
                .as_str()
                .unwrap()
                .starts_with("no model connected"),
            "{problem}"
        );
    }

    let typo = json!({ "collection": "docs", "query": question, "provider": "typo" });
    let (status, problem) = call_json(&engine, "POST", "/v1/query", Some(typo)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{problem}");
    assert!(
        problem["detail"]
            .as_str()
            .unwrap()
            .contains("no LLM provider named 'typo'"),
        "{problem}"
    );

    let named =
        json!({ "collection": "docs", "query": question, "provider": "mock", "stream": false });
    let (generator, _) = generator_of(&engine, named).await;
    assert_eq!(generator, "mock/lumen-mock");
}

#[tokio::test]
async fn failing_provider_falls_back_to_a_checked_extractive_answer() {
    let dir = tempfile::tempdir().unwrap();
    let options = MockOptions {
        fail_every: Some(1),
        ..MockOptions::default()
    };
    let engine = engine_with_mock(dir.path(), options).await;
    let (status, bytes) = call(&engine, "POST", "/v1/query", Some(json!({ "collection": "docs", "query": "What happens when the owner goes out of scope?", "stream": true }))).await;
    assert_eq!(status, StatusCode::OK);
    let events = sse_events(&bytes);
    let done = events
        .iter()
        .find(|e| e["type"] == "done")
        .expect("done event");
    assert!(
        done["generator"]
            .as_str()
            .unwrap()
            .starts_with("extractive"),
        "{done}"
    );
    assert!(events.iter().any(|e| e["type"] == "token"));
    assert!(events.iter().any(|e| e["type"] == "claim_check"));
}

#[tokio::test]
async fn uploaded_files_become_searchable_documents() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let (status, _) = call_json(
        &engine,
        "POST",
        "/v1/collections/docs/upload",
        Some(json!({ "files": [{ "name": "photo.png", "text": "x" }] })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = call_json(
        &engine,
        "POST",
        "/v1/collections/docs/upload",
        Some(json!({ "files": [{ "name": "a.pdf", "base64": "not base64!" }] })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let note = "# Kettles\n\nThe brass kettle whistles at exactly ninety degrees.";
    let teapot = BASE64.encode("# Teapots\n\nThe copper teapot hums before it boils.");
    let (status, job) = call_json(
        &engine,
        "POST",
        "/v1/collections/docs/upload",
        Some(json!({ "files": [
            { "name": "notes/kettle.md", "text": note },
            { "name": "notes/teapot.md", "base64": teapot },
            { "name": "photo.png", "text": "x" }
        ] })),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let path = format!("/v1/jobs/{}", job["id"].as_str().unwrap());
    let mut state = Value::Null;
    for _ in 0..200 {
        state = call_json(&engine, "GET", &path, None).await.1["status"].clone();
        if state != "queued" && state != "running" {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert_eq!(state, "succeeded");
    let (_, body) = call_json(
        &engine,
        "POST",
        "/v1/retrieve",
        Some(json!({ "collection": "docs", "query": "brass kettle whistles" })),
    )
    .await;
    assert_eq!(body["hits"][0]["document_uri"], "upload/notes/kettle.md");
    let (_, body) = call_json(
        &engine,
        "POST",
        "/v1/retrieve",
        Some(json!({ "collection": "docs", "query": "copper teapot hums" })),
    )
    .await;
    assert_eq!(body["hits"][0]["document_uri"], "upload/notes/teapot.md");
}

#[tokio::test]
async fn collections_fall_back_to_the_global_calibration_until_given_their_own() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let (_, global) = call_json(&engine, "GET", "/v1/calibration", None).await;
    let (status, inherited) =
        call_json(&engine, "GET", "/v1/calibration?collection=docs", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(inherited, global);

    let mut own = global.clone();
    own["threshold"] = json!(0.25);
    own["calibrated"] = json!(true);
    let (status, _) = call_json(
        &engine,
        "PUT",
        "/v1/calibration?collection=docs",
        Some(own.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, scoped) = call_json(&engine, "GET", "/v1/calibration?collection=docs", None).await;
    let (_, still_global) = call_json(&engine, "GET", "/v1/calibration", None).await;
    assert_eq!(scoped["threshold"], json!(0.25));
    assert_eq!(still_global, global);

    let reloaded = Engine::new(engine.config.clone()).unwrap();
    let docs = reloaded.collection("docs").unwrap();
    assert_eq!(reloaded.calibration_for(&docs.id).threshold, 0.25);
}

#[tokio::test]
async fn a_calibration_carries_its_risk_contract_and_refuses_one_for_another_threshold() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let (_, mut calibration) = call_json(&engine, "GET", "/v1/calibration", None).await;
    calibration["threshold"] = json!(0.9);
    calibration["contract"] = json!({
        "target_risk": 0.1,
        "confidence": 0.95,
        "cost_ratio": 5.0,
        "threshold": 0.9,
        "bound": 0.08,
        "guarantee": "With 95% confidence, at most 10% of the answers given are wrong.",
        "assumption": "same corpus, same kinds of question",
        "failure": "a wrong answer among the answers given",
        "calibration_run": "m11-b",
        "questions": 126,
        "created_at": "2026-11-16T19:44:12Z",
        "recalibrate_after_days": 30,
        "recalibrate_corpus_change": 0.1
    });
    let (status, _) = call_json(
        &engine,
        "PUT",
        "/v1/calibration?collection=docs",
        Some(calibration.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, scoped) = call_json(&engine, "GET", "/v1/calibration?collection=docs", None).await;
    assert_eq!(
        scoped["contract"]["guarantee"],
        calibration["contract"]["guarantee"]
    );

    calibration["threshold"] = json!(0.8);
    let (status, _) = call_json(
        &engine,
        "PUT",
        "/v1/calibration?collection=docs",
        Some(calibration),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn as_of_replays_the_corpus_and_superseded_evidence_is_stale() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let collection = engine.collection("docs").unwrap();
    let docs: Vec<SourceDoc> = [
        (
            "kettles-v1.md",
            "# Kettle limit

The kettle fill limit is two litres of water.",
        ),
        (
            "kettles-v2.md",
            "---
valid_from: 2099-01-01
supersedes: kettles-v1.md
---
# Kettle limit

The kettle fill limit is three litres of water.",
        ),
    ]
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
    let retrieve = |as_of: Option<&str>| {
        let engine = engine.clone();
        let body =
            json!({ "collection": "docs", "query": "kettle fill limit litres", "as_of": as_of });
        async move { call_json(&engine, "POST", "/v1/retrieve", Some(body)).await }
    };
    let uris = |body: &Value| -> Vec<String> {
        body["hits"]
            .as_array()
            .unwrap()
            .iter()
            .map(|h| h["document_uri"].as_str().unwrap().to_string())
            .collect()
    };
    let (status, now) = retrieve(None).await;
    assert_eq!(status, StatusCode::OK, "{now}");
    assert!(!uris(&now).contains(&"kettles-v2.md".to_string()), "{now}");
    assert!(now.get("stale").is_none(), "{now}");
    let (_, later) = retrieve(Some("2100-01-01")).await;
    assert_eq!(uris(&later)[0], "kettles-v2.md", "{later}");
    assert_eq!(later["stale"].as_array().unwrap().len(), 1, "{later}");
    let (_, before) = retrieve(Some("2000-01-01")).await;
    assert!(uris(&before).is_empty(), "{before}");
    let (status, _) = retrieve(Some("someday")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn as_of_searches_the_revision_that_was_live_at_that_time() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let collection = engine.collection("docs").unwrap();
    let pipeline = engine.pipeline(None).unwrap();
    let ingest = |text: &str| {
        let doc = SourceDoc {
            uri: "retention.md".into(),
            title: "Retention".into(),
            kind: DocKind::Markdown,
            language: None,
            text: text.into(),
        };
        let (engine, collection, pipeline) = (engine.clone(), collection.clone(), pipeline.clone());
        async move {
            engine
                .ingest(&collection, vec![doc].into(), &pipeline, |_, _| {})
                .await
                .unwrap()
        }
    };
    ingest("# Retention\n\nAudit logs are retained for thirty days before deletion.").await;
    tokio::time::sleep(std::time::Duration::from_millis(30)).await;
    let between = lumen_core::temporal::iso_time(lumen_core::now_ms());
    tokio::time::sleep(std::time::Duration::from_millis(30)).await;
    ingest("# Retention\n\nAudit logs are retained for ninety days before deletion.").await;
    let retention = |as_of: Option<String>| {
        let engine = engine.clone();
        let body = json!({ "collection": "docs", "query": "how long are audit logs retained", "as_of": as_of });
        async move {
            let (status, body) = call_json(&engine, "POST", "/v1/retrieve", Some(body)).await;
            assert_eq!(status, StatusCode::OK, "{body}");
            body["hits"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|h| h["document_uri"] == "retention.md")
                .map(|h| {
                    (
                        h["chunk"]["text"].as_str().unwrap().to_string(),
                        h["chunk"]["revision"].as_u64().unwrap(),
                    )
                })
                .collect::<Vec<_>>()
        }
    };
    let now = retention(None).await;
    assert_eq!(now.len(), 1, "{now:?}");
    assert!(now[0].0.contains("ninety") && now[0].1 == 2, "{now:?}");
    let past = retention(Some(between)).await;
    assert_eq!(past.len(), 1, "{past:?}");
    assert!(past[0].0.contains("thirty") && past[0].1 == 1, "{past:?}");
    let later = retention(Some("2999-01-01".into())).await;
    assert!(later[0].0.contains("ninety"), "{later:?}");
}

#[tokio::test]
async fn time_words_in_the_question_pick_the_valid_documents() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let collection = engine.collection("docs").unwrap();
    let pipeline = engine.pipeline(None).unwrap();
    let doc = |uri: &str, text: &str| SourceDoc {
        uri: uri.into(),
        title: uri.into(),
        kind: DocKind::Markdown,
        language: None,
        text: text.into(),
    };
    let old = lumen_ingest::Loaded {
        validity: lumen_core::temporal::Validity {
            valid_until: lumen_core::temporal::parse_time("2024-01-01"),
            ..Default::default()
        },
        ..vec![doc(
            "upload-v1.md",
            "# Upload limit\n\nThe upload size limit is ten megabytes per file.",
        )]
        .into()
    };
    engine
        .ingest(&collection, old, &pipeline, |_, _| {})
        .await
        .unwrap();
    let rest = vec![
        doc(
            "upload-v2.md",
            "---\nvalid_from: 2024-01-01\nsupersedes: upload-v1.md\n---\n# Upload limit\n\nThe upload size limit is fifty megabytes per file.",
        ),
        doc(
            "CHANGELOG.md",
            "# Changelog\n\n## [2.0.0] - 2024-01-01\n\nRaised the upload limit.\n",
        ),
    ];
    engine
        .ingest(&collection, rest.into(), &pipeline, |_, _| {})
        .await
        .unwrap();
    let ask = |query: &str| {
        let engine = engine.clone();
        let body = json!({ "collection": "docs", "query": query });
        async move {
            let (status, body) = call_json(&engine, "POST", "/v1/retrieve", Some(body)).await;
            assert_eq!(status, StatusCode::OK, "{body}");
            let uris: Vec<String> = body["hits"]
                .as_array()
                .unwrap()
                .iter()
                .map(|h| h["document_uri"].as_str().unwrap().to_string())
                .collect();
            (uris, body)
        }
    };
    let (uris, now) = ask("what is the upload size limit").await;
    assert!(uris.contains(&"upload-v2.md".to_string()), "{now}");
    assert!(now.get("valid_at").is_none(), "{now}");
    assert_eq!(now["stale"].as_array().map(Vec::len), Some(1), "{now}");
    for query in [
        "what was the upload size limit in 2023",
        "upload size limit before 2.0",
    ] {
        let (uris, then) = ask(query).await;
        assert_eq!(then["valid_at"], "2023-12-31T23:59:59.999Z", "{then}");
        assert!(uris.contains(&"upload-v1.md".to_string()), "{then}");
        assert!(!uris.contains(&"upload-v2.md".to_string()), "{then}");
        assert!(then.get("stale").is_none(), "{then}");
    }
}

#[tokio::test]
async fn documents_not_yet_valid_do_not_crowd_out_the_valid_one() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let collection = engine.collection("docs").unwrap();
    let pipeline = engine.pipeline(None).unwrap();
    let mut docs = vec![SourceDoc {
        uri: "limit-2023.md".into(),
        title: "limit-2023.md".into(),
        kind: DocKind::Markdown,
        language: None,
        text: "---\nvalid_until: 2024-01-01\n---\n# Notes\n\nThe upload limit is ten megabytes."
            .into(),
    }];
    for year in 2024..2030 {
        docs.push(SourceDoc {
            uri: format!("limit-{year}.md"),
            title: format!("limit-{year}.md"),
            kind: DocKind::Markdown,
            language: None,
            text: format!(
                "---\nvalid_from: {year}-01-01\n---\n# Upload limit\n\nThe upload limit for every upload is a larger upload limit in {year}."
            ),
        });
    }
    engine
        .ingest(&collection, docs.into(), &pipeline, |_, _| {})
        .await
        .unwrap();
    let body = json!({ "collection": "docs", "query": "upload limit in 2023", "k": 1 });
    let (status, body) = call_json(&engine, "POST", "/v1/retrieve", Some(body)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["hits"][0]["document_uri"], "limit-2023.md", "{body}");
}

#[tokio::test]
async fn remap_follows_spans_through_an_edit_and_reports_survival() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let old = "# Limits\n\nThe timeout is thirty seconds.\nCaches expire hourly.\n";
    let new = "# Limits\n\nA new opening line.\n\nThe timeout is thirty seconds.\n";
    let body = |method: &str| json!({ "old": old, "new": new, "spans": [[10, 40], [41, 62]], "method": method });
    let (status, both) = call_json(&engine, "POST", "/v1/remap", Some(body("both"))).await;
    assert_eq!(status, StatusCode::OK, "{both}");
    assert_eq!(both["spans"][0]["kind"], "moved", "{both}");
    assert_eq!(both["spans"][0]["start"], 31, "{both}");
    assert_eq!(both["spans"][1]["kind"], "stale", "{both}");
    assert_eq!(both["report"]["survival"], 0.5, "{both}");
    let (status, _) = call_json(
        &engine,
        "POST",
        "/v1/remap",
        Some(json!({ "old": old, "new": new, "spans": [[10, 999]] })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_stray_index_is_removed_with_its_files_but_the_default_stays() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let collection = engine.collection("docs").unwrap();
    let default = engine.default_index(&collection).unwrap();
    let (stray, _) = engine
        .store
        .find_or_create_index(
            &collection.id,
            "stray-chunker",
            "hash-256",
            "flat",
            256,
            &json!({}),
        )
        .unwrap();
    engine.index(&stray.id).await.unwrap();
    let files = dir.path().join("indexes").join(&stray.id);
    assert!(files.exists());
    let refused = engine.remove_index(&default).await.unwrap_err();
    assert!(refused.to_string().contains("default index"));
    assert!(engine.store.index(&default).unwrap().is_some());
    assert_eq!(engine.remove_index(&stray.id).await.unwrap().id, stray.id);
    assert!(!files.exists());
    assert!(engine.store.index(&stray.id).unwrap().is_none());
    assert!(engine.remove_index(&stray.id).await.is_err());
    assert_eq!(engine.store.indexes(&collection.id).unwrap().len(), 1);
}

async fn call_as(
    engine: &Arc<Engine>,
    key: &str,
    method: &str,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let app = lumen_server::api::router(engine.clone());
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .header("authorization", format!("Bearer {key}"))
        .body(
            body.map(|b| Body::from(b.to_string()))
                .unwrap_or_else(Body::empty),
        )
        .unwrap();
    let response = app.oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 64 << 20)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

fn key_in(engine: &Engine, name: &str, groups: &[&str]) -> String {
    key_as(engine, name, groups, None)
}

fn key_as(engine: &Engine, name: &str, groups: &[&str], role: Option<lumen_store::Role>) -> String {
    let key = lumen_server::api::guard::generate_key();
    let groups: Vec<String> = groups.iter().map(|g| g.to_string()).collect();
    engine
        .store
        .insert_api_key(
            name,
            &key[..12],
            &lumen_server::api::guard::hash_key(&key),
            &groups,
            role,
        )
        .unwrap();
    key
}

#[tokio::test]
async fn creating_an_existing_collection_never_changes_who_can_read_it() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let team = engine
        .store
        .create_collection("team", LlmPolicy::LocalOnly)
        .unwrap();
    engine
        .store
        .set_read_groups(&team.id, &["eng".into()])
        .unwrap();
    let scoped = key_in(&engine, "scoped", &["eng"]);
    let wider = key_in(&engine, "wider", &["eng", "sales"]);

    for (key, name, groups) in [
        (&scoped, "docs", json!([])),
        (&wider, "team", json!(["eng"])),
    ] {
        let body = json!({ "name": name });
        let (status, returned) = call_as(&engine, key, "POST", "/v1/collections", Some(body)).await;
        assert_eq!(status, StatusCode::CREATED, "{returned}");
        assert_eq!(returned["read_groups"], groups, "{name}");
        let kept = engine.collection(name).unwrap();
        assert_eq!(json!(kept.read_groups), groups, "{name}");
    }

    let outsider = key_in(&engine, "outsider", &["sales"]);
    let body = json!({ "name": "team" });
    let (status, hidden) = call_as(&engine, &outsider, "POST", "/v1/collections", Some(body)).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{hidden}");
    assert!(hidden.get("read_groups").is_none(), "{hidden}");
    let call = tool(
        "index_source",
        json!({ "urls": ["http://127.0.0.1:9/a"], "collection": "team" }),
    );
    let (status, refused) = call_as(&engine, &outsider, "POST", "/mcp", Some(call)).await;
    assert_eq!(refused["result"]["isError"], true, "{status} {refused}");
    let message = refused["result"]["structuredContent"]["error"]
        .as_str()
        .unwrap();
    assert!(message.contains("collection 'team'"), "{message}");
    assert_eq!(engine.collection("team").unwrap().read_groups, ["eng"]);

    let body = json!({ "name": "fresh" });
    let (status, made) = call_as(&engine, &wider, "POST", "/v1/collections", Some(body)).await;
    assert_eq!(status, StatusCode::CREATED, "{made}");
    assert_eq!(made["read_groups"], json!(["eng", "sales"]));
}

#[tokio::test]
async fn key_roles_decide_who_can_change_what() {
    use lumen_store::Role;
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let reader = key_as(&engine, "reader", &["*"], Some(Role::Reader));
    let editor = key_as(&engine, "editor", &["team"], None);
    let admin = key_in(&engine, "admin", &["*"]);

    let (status, listed) = call_as(&engine, &reader, "GET", "/v1/collections", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(names(&listed, "name"), ["docs"]);
    let search = json!({ "collection": "docs", "query": "ownership", "k": 1 });
    let (status, _) = call_as(&engine, &reader, "POST", "/v1/retrieve", Some(search)).await;
    assert_eq!(status, StatusCode::OK);

    let create = json!({ "name": "notes" });
    let (status, denied) = call_as(
        &engine,
        &reader,
        "POST",
        "/v1/collections",
        Some(create.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{denied}");
    assert!(
        denied["detail"].as_str().unwrap().contains("editor"),
        "{denied}"
    );
    let urls = json!({ "urls": ["https://example.com/a"] });
    let (status, _) = call_as(
        &engine,
        &reader,
        "POST",
        "/v1/collections/docs/ingest",
        Some(urls),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = call_as(
        &engine,
        &reader,
        "POST",
        "/v1/collections/docs/upload",
        Some(json!({ "files": [{ "name": "a.md", "text": "# A" }] })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, made) = call_as(&engine, &editor, "POST", "/v1/collections", Some(create)).await;
    assert_eq!(status, StatusCode::CREATED, "{made}");
    assert_eq!(made["read_groups"], json!(["team"]));
    let (_, listed) = call_as(&engine, &reader, "GET", "/v1/collections", None).await;
    assert_eq!(names(&listed, "name"), ["docs", "notes"]);
    let outsider = key_in(&engine, "outsider", &["eng"]);
    let (status, _) = call_as(&engine, &outsider, "GET", "/v1/collections/notes", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let path = json!({ "source": dir.path().to_string_lossy() });
    let (status, _) = call_as(
        &engine,
        &editor,
        "POST",
        "/v1/collections/notes/ingest",
        Some(path.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let policy = json!({ "llm_policy": "no_llm" });
    let (status, _) = call_as(
        &engine,
        &editor,
        "PATCH",
        "/v1/collections/notes",
        Some(policy.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = call_as(&engine, &editor, "GET", "/v1/keys", None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, body) = call_as(
        &engine,
        &editor,
        "POST",
        "/mcp",
        Some(tool(
            "index_source",
            json!({ "source": dir.path().to_string_lossy(), "collection": "notes" }),
        )),
    )
    .await;
    assert_eq!(body["result"]["isError"], true, "{status} {body}");
    let message = body["result"]["structuredContent"]["error"]
        .as_str()
        .unwrap();
    assert!(message.contains("admin"), "{message}");

    let (status, body) = call_as(
        &engine,
        &admin,
        "PATCH",
        "/v1/collections/notes",
        Some(policy),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["llm_policy"], "no_llm");
    let (status, created) = call_as(
        &engine,
        &admin,
        "POST",
        "/v1/keys",
        Some(json!({ "name": "ro", "groups": ["*"], "role": "reader" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(created["role"], "reader");
    let (_, created) = call_as(
        &engine,
        &admin,
        "POST",
        "/v1/keys",
        Some(json!({ "name": "team", "groups": ["team"] })),
    )
    .await;
    assert_eq!(created["role"], "editor");
    let (status, _) = call_as(
        &engine,
        &admin,
        "POST",
        "/v1/keys",
        Some(json!({ "name": "bad", "role": "owner" })),
    )
    .await;
    assert!(status.is_client_error());
}

fn names(list: &Value, field: &str) -> Vec<String> {
    let mut out: Vec<String> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c[field].as_str().unwrap().to_string())
        .collect();
    out.sort();
    out
}

fn tool(name: &str, arguments: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": name, "arguments": arguments } })
}

#[tokio::test]
async fn collection_groups_decide_who_can_read_on_every_route() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let hr = engine
        .store
        .create_collection("hr", LlmPolicy::LocalOnly)
        .unwrap();
    let pipeline = engine.pipeline(None).unwrap();
    let doc = SourceDoc {
        uri: "salaries.md".into(),
        title: "salaries.md".into(),
        kind: DocKind::Markdown,
        language: None,
        text: "# Salaries\n\nThe salary review for engineers happens every March. Bonus payments are approved by the people team.".into(),
    };
    engine
        .ingest(&hr, vec![doc].into(), &pipeline, |_, _| {})
        .await
        .unwrap();
    engine
        .store
        .set_read_groups(&hr.id, &["hr".into()])
        .unwrap();
    let reader = key_in(&engine, "reader", &["hr"]);
    let outsider = key_in(&engine, "outsider", &["eng"]);
    let admin = key_in(&engine, "admin", &["*"]);

    let (_, listed) = call_as(&engine, &outsider, "GET", "/v1/collections", None).await;
    assert_eq!(names(&listed, "name"), ["docs"]);
    let (_, listed) = call_as(&engine, &reader, "GET", "/v1/collections", None).await;
    assert_eq!(names(&listed, "name"), ["docs", "hr"]);
    let (_, listed) = call_as(&engine, &admin, "GET", "/v1/collections", None).await;
    assert_eq!(names(&listed, "name"), ["docs", "hr"]);

    let (status, missing) = call_as(&engine, &outsider, "GET", "/v1/collections/nope", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, hidden) = call_as(&engine, &outsider, "GET", "/v1/collections/hr", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(hidden["title"], missing["title"]);
    assert_eq!(hidden["status"], 404);

    for uri in [
        "/v1/collections/hr",
        "/v1/collections/hr/documents",
        "/v1/collections/hr/indexes",
    ] {
        let (status, _) = call_as(&engine, &outsider, "GET", uri, None).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
        let (status, body) = call_as(&engine, &reader, "GET", uri, None).await;
        assert_eq!(status, StatusCode::OK, "{uri} {body}");
    }

    let search = json!({ "collection": "hr", "query": "salary review", "k": 3 });
    let (status, _) = call_as(
        &engine,
        &outsider,
        "POST",
        "/v1/retrieve",
        Some(search.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, found) = call_as(&engine, &reader, "POST", "/v1/retrieve", Some(search)).await;
    assert_eq!(status, StatusCode::OK, "{found}");
    let doc_id = found["hits"][0]["chunk"]["document_id"]
        .as_str()
        .unwrap()
        .to_string();
    let open = json!({ "collection": "docs", "query": "ownership", "k": 1 });
    let (status, _) = call_as(&engine, &outsider, "POST", "/v1/retrieve", Some(open)).await;
    assert_eq!(status, StatusCode::OK);

    let ask = json!({ "collection": "hr", "query": "When is the salary review?", "stream": false });
    let (status, _) = call_as(&engine, &outsider, "POST", "/v1/query", Some(ask.clone())).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, events) = call_as(&engine, &reader, "POST", "/v1/query", Some(ask)).await;
    assert_eq!(status, StatusCode::OK, "{events}");
    let trace_id = events.as_array().unwrap().last().unwrap()["trace_id"]
        .as_str()
        .unwrap()
        .to_string();
    trace_written(&engine, &trace_id).await;

    for uri in [
        format!("/v1/documents/{doc_id}"),
        format!("/v1/documents/{doc_id}/source?start=0&end=10&context=0"),
        format!("/v1/documents/{doc_id}/revisions"),
        format!("/v1/traces/{trace_id}"),
        format!("/v1/traces/{trace_id}/provenance"),
    ] {
        let (status, _) = call_as(&engine, &outsider, "GET", &uri, None).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
        let (status, body) = call_as(&engine, &reader, "GET", &uri, None).await;
        assert_eq!(status, StatusCode::OK, "{uri} {body}");
    }
    let (_, traces) = call_as(&engine, &outsider, "GET", "/v1/traces", None).await;
    assert!(
        traces
            .as_array()
            .unwrap()
            .iter()
            .all(|t| t["id"] != trace_id.as_str())
    );
    let (_, traces) = call_as(&engine, &reader, "GET", "/v1/traces", None).await;
    assert!(
        traces
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["id"] == trace_id.as_str())
    );

    let (_, models) = call_as(&engine, &outsider, "GET", "/v1/models", None).await;
    assert_eq!(names(&models["data"], "id"), ["lumen/docs"]);
    let (_, models) = call_as(&engine, &reader, "GET", "/v1/models", None).await;
    assert_eq!(names(&models["data"], "id"), ["lumen/docs", "lumen/hr"]);
    let chat = json!({ "model": "lumen/hr", "messages": [{ "role": "user", "content": "When is the salary review?" }] });
    let (status, _) = call_as(
        &engine,
        &outsider,
        "POST",
        "/v1/chat/completions",
        Some(chat.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, body) =
        call_as(&engine, &reader, "POST", "/v1/chat/completions", Some(chat)).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let list = tool("list_collections", json!({}));
    let (_, listed) = call_as(&engine, &outsider, "POST", "/mcp", Some(list.clone())).await;
    assert_eq!(
        names(
            &listed["result"]["structuredContent"]["collections"],
            "name"
        ),
        ["docs"]
    );
    let (_, listed) = call_as(&engine, &reader, "POST", "/mcp", Some(list)).await;
    assert_eq!(
        names(
            &listed["result"]["structuredContent"]["collections"],
            "name"
        ),
        ["docs", "hr"]
    );
    for (name, arguments) in [
        (
            "search_knowledge",
            json!({ "query": "salary review", "collection": "hr" }),
        ),
        (
            "ask_knowledge",
            json!({ "question": "When is the salary review?", "collection": "hr" }),
        ),
        (
            "get_source",
            json!({ "document_id": doc_id, "start": 0, "end": 10, "context": 0 }),
        ),
    ] {
        let (_, denied) = call_as(
            &engine,
            &outsider,
            "POST",
            "/mcp",
            Some(tool(name, arguments.clone())),
        )
        .await;
        assert_eq!(denied["result"]["isError"], true, "{name} {denied}");
        let message = denied["result"]["structuredContent"]["error"]
            .as_str()
            .unwrap();
        assert!(message.contains("not found"), "{message}");
        assert!(!message.contains("Salaries"), "{message}");
        let (_, allowed) = call_as(
            &engine,
            &reader,
            "POST",
            "/mcp",
            Some(tool(name, arguments)),
        )
        .await;
        assert_eq!(allowed["result"]["isError"], false, "{name} {allowed}");
    }

    let (status, body) = call_as(&engine, &reader, "GET", "/v1/keys", None).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    let (status, _) = call_as(
        &engine,
        &reader,
        "POST",
        "/v1/keys",
        Some(json!({ "name": "x" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, keys) = call_as(&engine, &admin, "GET", "/v1/keys", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(keys.as_array().unwrap().len(), 3);
    let (status, created) = call_as(
        &engine,
        &admin,
        "POST",
        "/v1/keys",
        Some(json!({ "name": "api", "groups": ["hr"] })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(created["groups"], json!(["hr"]));
    let (_, listed) = call_as(
        &engine,
        created["key"].as_str().unwrap(),
        "GET",
        "/v1/collections",
        None,
    )
    .await;
    assert_eq!(names(&listed, "name"), ["docs", "hr"]);
    let (status, _) = call_as(
        &engine,
        &outsider,
        "POST",
        "/v1/collections",
        Some(json!({ "name": "hr" })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    engine.store.set_read_groups(&hr.id, &[]).unwrap();
    let (status, _) = call_as(&engine, &outsider, "GET", "/v1/collections/hr", None).await;
    assert_eq!(status, StatusCode::OK);
}

async fn recording_llm() -> (String, Arc<std::sync::atomic::AtomicUsize>) {
    let seen = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counter = seen.clone();
    let app = axum::Router::new().fallback(move || {
        let counter = counter.clone();
        async move {
            counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            StatusCode::SERVICE_UNAVAILABLE
        }
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://{addr}/v1"), seen)
}

async fn recorded_engine(
    dir: &std::path::Path,
    no_llm: bool,
    policy: LlmPolicy,
) -> (Arc<Engine>, Arc<std::sync::atomic::AtomicUsize>) {
    let (url, seen) = recording_llm().await;
    let engine = engine_with(dir, |config| {
        config.no_llm = no_llm;
        config.providers = vec![ProviderConfig {
            name: "recorder".into(),
            base_url: url,
            model: "m".into(),
            api_key_env: None,
            local: Some(true),
            max_concurrency: 1,
            timeout_secs: 5,
            kind: ProviderKind::Openai,
            api_version: None,
            named_only: false,
            openai_effort: Default::default(),
            openai_address: None,
        }];
    })
    .await;
    let docs = engine.store.collection("docs").unwrap().unwrap();
    engine.store.set_policy(&docs.id, policy).unwrap();
    (engine, seen)
}

async fn judge_checked_engine(
    dir: &std::path::Path,
    judge_url: &str,
    no_llm: bool,
    policy: LlmPolicy,
) -> Arc<Engine> {
    let backend = dir.join("models").join("backends").join("recording-judge");
    std::fs::create_dir_all(&backend).unwrap();
    let record = json!({
        "name": "recording-judge",
        "provider": { "name": "judge", "base_url": judge_url, "model": "m", "timeout_secs": 2 }
    });
    std::fs::write(backend.join("judge.json"), record.to_string()).unwrap();
    let options = MockOptions {
        reply: Some("A Rust value never has two owners. [S1]".into()),
        ..MockOptions::default()
    };
    let engine = build_engine(dir, options, |c| {
        c.no_llm = no_llm;
        c.verify_open = true;
        c.pipeline.verify.model = "recording-judge".into();
    })
    .await;
    let docs = engine.store.collection("docs").unwrap().unwrap();
    engine.store.set_policy(&docs.id, policy).unwrap();
    engine
}

#[tokio::test]
async fn a_judge_checker_reads_nothing_when_no_llm_may() {
    for (no_llm, policy) in [
        (false, LlmPolicy::NoLlm),
        (true, LlmPolicy::LocalOnly),
        (true, LlmPolicy::RemoteAllowed),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (url, seen) = recording_llm().await;
        let engine = judge_checked_engine(dir.path(), &url, no_llm, policy).await;
        failed_answer(&engine).await;
        if no_llm {
            let (status, problem) = verify_as(&engine, None).await;
            assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{problem}");
            assert_eq!(problem["type"], "/problems/verify/backend-failed");
        }
        assert_eq!(
            seen.load(std::sync::atomic::Ordering::SeqCst),
            0,
            "{no_llm} {policy:?}"
        );
    }
}

#[tokio::test]
async fn a_judge_checker_follows_the_collection_policy() {
    for policy in [LlmPolicy::LocalOnly, LlmPolicy::RemoteAllowed] {
        let dir = tempfile::tempdir().unwrap();
        let (url, seen) = recording_llm().await;
        let engine = judge_checked_engine(dir.path(), &url, false, policy).await;
        failed_answer(&engine).await;
        assert!(
            seen.load(std::sync::atomic::Ordering::SeqCst) > 0,
            "{policy:?}"
        );
    }
    let dir = tempfile::tempdir().unwrap();
    let engine = judge_checked_engine(
        dir.path(),
        "http://192.0.2.7:9/v1",
        false,
        LlmPolicy::LocalOnly,
    )
    .await;
    assert!(matches!(
        engine
            .verifier("recording-judge", LlmPolicy::LocalOnly)
            .await,
        Err(lumen_core::Error::Policy(_))
    ));
    failed_answer(&engine).await;
}

async fn generator_of(engine: &Arc<Engine>, query: Value) -> (String, String) {
    let (status, events) = call_json(engine, "POST", "/v1/query", Some(query)).await;
    assert_eq!(status, StatusCode::OK, "{events}");
    let events = events.as_array().unwrap();
    let answer: String = events
        .iter()
        .filter(|e| e["type"] == "token")
        .filter_map(|e| e["text"].as_str())
        .collect();
    let done = events.iter().find(|e| e["type"] == "done").unwrap();
    (done["generator"].as_str().unwrap().to_string(), answer)
}

async fn every_answer_path(engine: &Arc<Engine>) {
    let question = "How many mutable references can exist at a time?";
    let (generator, answer) = generator_of(
        engine,
        json!({ "collection": "docs", "query": question, "stream": false }),
    )
    .await;
    assert_eq!(generator, "extractive (no_llm)");
    assert!(!answer.trim().is_empty());
    let asked = mcp_tool(
        engine,
        "ask_knowledge",
        json!({ "collection": "docs", "question": question }),
    )
    .await;
    assert!(asked["result"].is_object(), "{asked}");
    assert_ne!(asked["result"]["isError"], true, "{asked}");
    let (status, chat) = call_json(
        engine,
        "POST",
        "/v1/chat/completions",
        Some(
            json!({ "model": "lumen/docs", "messages": [{ "role": "user", "content": question }] }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{chat}");
    let (status, bytes) = call(
        engine,
        "POST",
        "/v1/query",
        Some(json!({ "collection": "docs", "query": question, "provider": "recorder", "stream": false })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let problem: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(problem["type"], "/problems/forbidden", "{problem}");
    assert!(
        problem["detail"].as_str().unwrap().contains("recorder"),
        "{problem}"
    );
}

#[tokio::test]
async fn a_no_llm_collection_sends_nothing_to_any_llm() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, seen) = recorded_engine(dir.path(), false, LlmPolicy::NoLlm).await;
    every_answer_path(&engine).await;
    assert_eq!(seen.load(std::sync::atomic::Ordering::SeqCst), 0);

    let docs = engine.store.collection("docs").unwrap().unwrap();
    engine
        .store
        .set_policy(&docs.id, LlmPolicy::LocalOnly)
        .unwrap();
    let (generator, _) = generator_of(
        &engine,
        json!({ "collection": "docs", "query": "How many mutable references can exist at a time?", "stream": false }),
    )
    .await;
    assert_eq!(generator, "extractive (provider unavailable)");
    assert!(seen.load(std::sync::atomic::Ordering::SeqCst) > 0);
}

#[tokio::test]
async fn lumen_no_llm_overrides_a_remote_allowed_collection() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, seen) = recorded_engine(dir.path(), true, LlmPolicy::RemoteAllowed).await;
    every_answer_path(&engine).await;
    assert_eq!(seen.load(std::sync::atomic::Ordering::SeqCst), 0);
}

#[tokio::test]
async fn collections_accept_and_report_the_no_llm_policy() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let (status, made) = call_json(
        &engine,
        "POST",
        "/v1/collections",
        Some(json!({ "name": "private", "llm_policy": "no_llm" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{made}");
    assert_eq!(made["llm_policy"], "no_llm");
    let stored = engine.store.collection("private").unwrap().unwrap();
    assert_eq!(stored.llm_policy, LlmPolicy::NoLlm);
}

const SUPPORTED: &str = "Lifetimes ensure that references are valid as long as we need them to be [S1]. Every reference in Rust has a lifetime, which is the scope for which that reference is valid [S1].";
const FABRICATED: &str = "Lifetimes were introduced in 1850 by the Royal Society [S1].";
const FABRICATED_MARK: &str = "introduced in 1850 by the Royal Society";

fn reply(text: &str) -> MockOptions {
    MockOptions {
        reply: Some(text.into()),
        ..Default::default()
    }
}

async fn native(engine: &Arc<Engine>, question: &str, extra: Value) -> Vec<Value> {
    let mut body = json!({ "collection": "docs", "query": question, "stream": false });
    body.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    let (status, events) = call_json(engine, "POST", "/v1/query", Some(body)).await;
    assert_eq!(status, StatusCode::OK, "{events}");
    events.as_array().unwrap().clone()
}

fn done_of(events: &[Value]) -> &Value {
    events.iter().find(|e| e["type"] == "done").unwrap()
}

fn verdicts(events: &[Value]) -> Vec<String> {
    events
        .iter()
        .filter(|e| e["type"] == "claim_check")
        .map(|e| format!("{}: {}", e["verdict"], e["sentence"]))
        .collect()
}

fn chat(question: &str, stream: bool) -> Value {
    json!({ "model": "lumen/docs", "stream": stream, "messages": [{ "role": "user", "content": question }] })
}

async fn chat_stream(engine: &Arc<Engine>, question: &str) -> (String, Vec<Value>) {
    let (status, bytes) = call(
        engine,
        "POST",
        "/v1/chat/completions",
        Some(chat(question, true)),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let raw = String::from_utf8(bytes).unwrap();
    let events = sse_events(raw.as_bytes());
    (raw, events)
}

fn streamed_content(events: &[Value]) -> String {
    events
        .iter()
        .filter_map(|e| e["choices"][0]["delta"]["content"].as_str())
        .collect()
}

fn stop_meta(events: &[Value]) -> &Value {
    &events
        .iter()
        .find(|e| e["choices"][0]["finish_reason"] == "stop")
        .unwrap()["lumen"]
}

#[tokio::test]
async fn a_partly_unsupported_answer_is_never_streamed_unchecked() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine_with_mock(dir.path(), reply(&format!("{SUPPORTED} {FABRICATED}"))).await;
    let question = "Do lifetimes ensure that references are valid as long as we need them to be?";
    let events = native(&engine, question, json!({})).await;
    let checks = verdicts(&events);
    assert!(
        checks.iter().any(|c| c.starts_with("\"supported\"")),
        "{checks:?}"
    );
    assert!(
        checks
            .iter()
            .any(|c| c.contains(FABRICATED_MARK) && !c.starts_with("\"supported\"")),
        "{checks:?}"
    );
    let done = done_of(&events);
    assert_eq!(done["status"], "verified", "{done}");
    let (raw, streamed) = chat_stream(&engine, question).await;
    let content = streamed_content(&streamed);
    assert!(!content.contains(FABRICATED_MARK), "{content}");
    assert!(content.contains("Lifetimes ensure"), "{content}");
    assert_eq!(stop_meta(&streamed)["status"], "verified");
    assert!(raw.trim_end().ends_with("data: [DONE]"), "{raw}");
    let (status, whole) = call_json(
        &engine,
        "POST",
        "/v1/chat/completions",
        Some(chat(question, false)),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{whole}");
    assert_eq!(whole["choices"][0]["message"]["content"], content.as_str());
    assert_eq!(whole["lumen"]["status"], "verified");
    let asked = mcp_tool(
        &engine,
        "ask_knowledge",
        json!({ "collection": "docs", "question": question }),
    )
    .await;
    assert_eq!(asked["result"]["structuredContent"]["status"], "verified");
    let text = asked["result"]["content"][0]["text"].as_str().unwrap();
    assert!(!text.contains(FABRICATED_MARK), "{text}");
    assert!(text.contains("1 sentence was withheld"), "{text}");
    let trace_id = done["trace_id"].as_str().unwrap();
    trace_written(&engine, trace_id).await;
    let (_, prov) = call_json(
        &engine,
        "GET",
        &format!("/v1/traces/{trace_id}/provenance"),
        None,
    )
    .await;
    let id = format!("lumen:trace/{trace_id}/answer");
    let node = prov["@graph"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["@id"] == id.as_str())
        .unwrap();
    assert!(
        !node["prov:value"]
            .as_str()
            .unwrap()
            .contains(FABRICATED_MARK)
    );
    assert!(
        node["lumen:draft"]
            .as_str()
            .unwrap()
            .contains(FABRICATED_MARK)
    );
    assert_eq!(node["lumen:status"], "verified");
}

#[tokio::test]
async fn an_unsupported_answer_abstains_without_streaming_the_draft() {
    let dir = tempfile::tempdir().unwrap();
    let fabricated =
        format!("{FABRICATED} The Royal Society renamed lifetimes to scopes in 1851 [S1].");
    let engine = engine_with_mock(dir.path(), reply(&fabricated)).await;
    let question = "Which scope is a reference valid for in Rust?";
    let events = native(&engine, question, json!({})).await;
    let checks = verdicts(&events);
    assert!(!checks.is_empty(), "{events:?}");
    assert!(
        !checks.iter().any(|c| c.starts_with("\"supported\"")),
        "{checks:?}"
    );
    assert_eq!(done_of(&events)["status"], "abstained");
    let notice = events
        .iter()
        .find(|e| e["type"] == "abstain")
        .and_then(|e| e["message"].as_str())
        .unwrap()
        .to_string();
    let (_, streamed) = chat_stream(&engine, question).await;
    let content = streamed_content(&streamed);
    assert!(!content.contains(FABRICATED_MARK), "{content}");
    assert!(content.starts_with(&notice), "{content}");
    assert_eq!(stop_meta(&streamed)["status"], "abstained");
    let asked = mcp_tool(
        &engine,
        "ask_knowledge",
        json!({ "collection": "docs", "question": question }),
    )
    .await;
    assert_eq!(asked["result"]["structuredContent"]["status"], "abstained");
    let text = asked["result"]["content"][0]["text"].as_str().unwrap();
    let expected = format!("Not found: {}", notice.trim_end_matches('.'));
    assert!(text.starts_with(&expected), "{text}");
}

async fn assert_failed(options: MockOptions, question: &str) {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine_with_mock(dir.path(), options).await;
    let events = native(&engine, question, json!({})).await;
    let done = done_of(&events);
    assert_eq!(done["status"], "failed", "{done}");
    assert!(done["error"].is_string(), "{done}");
    assert!(done["verified_answer"].is_null(), "{done}");
    let repeat = native(&engine, question, json!({})).await;
    assert_eq!(done_of(&repeat)["status"], "failed");
    let (raw, streamed) = chat_stream(&engine, question).await;
    assert!(!raw.contains("[DONE]"), "{raw}");
    assert_eq!(streamed.last().unwrap()["error"]["type"], "server_error");
    assert!(streamed_content(&streamed).is_empty(), "{raw}");
    let (status, _) = call_json(
        &engine,
        "POST",
        "/v1/chat/completions",
        Some(chat(question, false)),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    let asked = mcp_tool(
        &engine,
        "ask_knowledge",
        json!({ "collection": "docs", "question": question }),
    )
    .await;
    assert_eq!(asked["result"]["isError"], true, "{asked}");
    let trace_id = done["trace_id"].as_str().unwrap();
    trace_written(&engine, trace_id).await;
    let (status, refused) = call_json(
        &engine,
        "POST",
        &format!("/v1/traces/{trace_id}/promote"),
        Some(json!({ "eval_set": "promoted" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    assert!(refused["detail"].as_str().unwrap().contains("failed"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_client_that_leaves_stops_the_generation() {
    let dir = tempfile::tempdir().unwrap();
    let options = MockOptions {
        generation_ms: 8_000,
        ..MockOptions::default()
    };
    let engine = engine_with_mock(dir.path(), options).await;
    let request = serde_json::from_value(json!({
        "collection": "docs",
        "query": "Do lifetimes ensure that references are valid as long as we need them to be?",
    }))
    .unwrap();
    let mut events = engine.answer(request, "api");
    while let Some(event) = events.recv().await {
        if event.name() == "token" {
            break;
        }
    }
    drop(events);
    let left = std::time::Instant::now();
    loop {
        let (_, bytes) = call(&engine, "GET", "/metrics", None).await;
        if String::from_utf8_lossy(&bytes).contains("lumen_requests_in_flight 0") {
            break;
        }
        assert!(
            left.elapsed() < std::time::Duration::from_secs(3),
            "the answer was still being generated"
        );
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
}

#[tokio::test]
async fn an_upstream_error_mid_answer_fails_every_surface() {
    let options = MockOptions {
        fail_after: Some(3),
        ..reply(SUPPORTED)
    };
    let dir = tempfile::tempdir().unwrap();
    let engine = engine_with_mock(dir.path(), options.clone()).await;
    let events = native(
        &engine,
        "Do lifetimes ensure that references are valid as long as we need them to be?",
        json!({}),
    )
    .await;
    assert!(events.iter().any(|e| e["type"] == "error"), "{events:?}");
    assert_failed(
        options,
        "Do lifetimes ensure that references are valid as long as we need them to be?",
    )
    .await;
}

#[tokio::test]
async fn a_body_cut_without_an_end_signal_fails() {
    let options = MockOptions {
        drop_after: Some(3),
        ..reply(SUPPORTED)
    };
    assert_failed(
        options,
        "Do lifetimes ensure that references are valid as long as we need them to be?",
    )
    .await;
}

#[tokio::test]
async fn an_unchecked_answer_is_provisional_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let engine = build_engine(dir.path(), reply(SUPPORTED), |c| {
        c.pipeline.verify.strict = false;
    })
    .await;
    let question = "What is the scope of a reference?";
    let events = native(&engine, question, json!({ "verify": false })).await;
    assert_eq!(done_of(&events)["status"], "provisional");
    let (_, streamed) = chat_stream(&engine, question).await;
    let content = streamed_content(&streamed);
    assert!(
        content.starts_with(lumen_core::events::PROVISIONAL_PREFIX),
        "{content}"
    );
    assert_eq!(stop_meta(&streamed)["status"], "provisional");
    let asked = mcp_tool(
        &engine,
        "ask_knowledge",
        json!({ "collection": "docs", "question": question }),
    )
    .await;
    assert_eq!(
        asked["result"]["structuredContent"]["status"],
        "provisional"
    );
    assert_eq!(
        asked["result"]["structuredContent"]["withheld_sentences"],
        0
    );
}

fn checker_of(claim: &lumen_store::ClaimRecord) -> (String, String) {
    let verifier: Vec<&str> = claim
        .model_id
        .split(';')
        .filter(|entry| entry.starts_with("verifier:"))
        .collect();
    (claim.backend.clone(), verifier.join(";"))
}

fn promote(engine: &Engine, kind: &str, scope: &str, payload: Value) {
    let new = lumen_store::NewArtefact {
        kind,
        scope,
        base_model: "lumen-verify",
        train_labels_hash: "h",
        payload,
        gate_report: None,
    };
    engine.store.promote_artefact(&new, 7).unwrap();
}

async fn decisions_with(fit: Option<(f64, f64)>) -> (Value, Vec<Value>) {
    let dir = tempfile::tempdir().unwrap();
    let options = reply(&format!("{SUPPORTED} {FABRICATED}"));
    let engine = build_engine(dir.path(), options, |c| {
        c.consolidation.display_probability = true;
    })
    .await;
    let question = "Do lifetimes ensure that references are valid as long as we need them to be?";
    let recipe = lumen_store::LoopRecipe {
        audit_p: 0.07,
        ..Default::default()
    };
    promote(
        &engine,
        lumen_store::RECIPE,
        "deployment",
        json!({ "knobs": recipe }),
    );

    let first = native(&engine, question, json!({})).await;
    let id = done_of(&first)["trace_id"].as_str().unwrap();
    trace_written(&engine, id).await;
    let collection = engine.collection("docs").unwrap().id;
    let (backend, verifier) = checker_of(&engine.store.claims_for_trace(id).unwrap()[0]);
    if let Some((alpha, beta)) = fit {
        let payload = json!({
            "alpha": alpha, "beta": beta, "backend": backend, "verifier": verifier,
            "since": null, "look": 50, "labels": 50, "answers": 50, "decision": "shown",
            "gain": 0.1, "gain_lower": 0.05, "reliability": [], "fitted_at": 7
        });
        let scope = format!("collection:{collection}");
        promote(&engine, lumen_store::DISPLAY, &scope, payload);
    }

    let events = native(&engine, question, json!({})).await;
    let done = done_of(&events);
    let id = done["trace_id"].as_str().unwrap();
    trace_written(&engine, id).await;
    let trace = engine.store.trace(id).unwrap().unwrap();
    let claims: Vec<Value> = engine
        .store
        .claims_for_trace(id)
        .unwrap()
        .iter()
        .map(|c| {
            json!({
                "sentence": c.sentence_index, "text": c.claim_text, "verdict": c.verdict,
                "score": c.score, "scores": c.scores, "cut": c.cut(),
                "audit_p": c.audit_p, "active_p": c.active_p
            })
        })
        .collect();
    let asked = mcp_tool(
        &engine,
        "ask_knowledge",
        json!({ "collection": "docs", "question": question }),
    )
    .await;
    let asked_text = asked["result"]["content"][0]["text"].as_str().unwrap();
    let (answer, _) = asked_text.split_once("\n\n[S1]").unwrap();
    let (_, streamed) = chat_stream(&engine, question).await;
    let (_, learn) = call_json(&engine, "GET", "/v1/learn", None).await;
    let scope = &learn["scopes"][0];
    let (_, detail) = call_json(&engine, "GET", &format!("/v1/traces/{id}"), None).await;
    let calibrated = detail["claim_rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["calibrated"].clone())
        .collect();
    let decided = json!({
        "checks": verdicts(&events),
        "status": done["status"],
        "abstained": done["abstained"],
        "released": done["verified_answer"],
        "shown_answer": trace.shown_answer,
        "chat": streamed_content(&streamed),
        "withheld": asked["result"]["structuredContent"]["withheld_sentences"],
        "asked": answer,
        "claims": claims,
        "cut": scope["cut"],
        "certified_cut": scope["certified_cut"],
    });
    (decided, calibrated)
}

#[tokio::test]
async fn an_answer_is_decided_the_same_with_the_chance_absent_correct_or_random() {
    let (absent, none) = decisions_with(None).await;
    assert_eq!(absent["withheld"], 1, "{absent}");
    assert!(absent["released"].is_string(), "{absent}");
    assert!(absent["cut"].is_number(), "{absent}");
    let claims = absent["claims"].as_array().unwrap();
    assert!(claims.len() > 1, "{absent}");
    assert!(claims.iter().all(|c| c["audit_p"] == 0.07), "{absent}");
    assert!(none.contains(&json!({ "state": "not_enough_labels" })));
    assert!(none.iter().all(|c| c["state"] != "shown"), "{none:?}");

    let mut shown = Vec::new();
    for fit in [(1.0, 0.4), (0.37, -2.81), (-7.3, 1.9)] {
        let (decided, calibrated) = decisions_with(Some(fit)).await;
        assert_eq!(decided, absent, "{fit:?}");
        assert!(
            calibrated.iter().any(|c| c["state"] == "shown"),
            "{calibrated:?}"
        );
        assert!(!shown.contains(&calibrated), "{calibrated:?}");
        shown.push(calibrated);
    }
}

fn verify_body() -> Value {
    json!({
        "format": lumen_verify::FORMAT,
        "answer": "Each value in Rust has an owner.",
        "passages": ["Each value in Rust has an owner. There can only be one owner at a time."]
    })
}

async fn verify_as(engine: &Arc<Engine>, key: Option<&str>) -> (StatusCode, Value) {
    verify_with(engine, key, verify_body()).await
}

async fn verify_with(engine: &Arc<Engine>, key: Option<&str>, body: Value) -> (StatusCode, Value) {
    let app = lumen_server::api::router(engine.clone());
    let mut request = Request::post("/v1/verify").header("content-type", "application/json");
    if let Some(key) = key {
        request = request.header("authorization", format!("Bearer {key}"));
    }
    let response = app
        .oneshot(request.body(Body::from(body.to_string())).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

#[tokio::test]
async fn verify_needs_a_key_unless_opened() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let (status, problem) = verify_as(&engine, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{problem}");
    assert!(
        problem["detail"]
            .as_str()
            .is_some_and(|d| d.contains("LUMEN_VERIFY_OPEN")),
        "{problem}"
    );
    let key = key_in(&engine, "verify", &["*"]);
    let (status, report) = verify_as(&engine, Some(&key)).await;
    assert_eq!(status, StatusCode::OK, "{report}");
    assert_eq!(report["status"], "supported");
    let open_dir = tempfile::tempdir().unwrap();
    let open = engine_with(open_dir.path(), |c| c.verify_open = true).await;
    let (status, report) = verify_as(&open, None).await;
    assert_eq!(status, StatusCode::OK, "{report}");
}

#[tokio::test]
async fn high_assurance_never_falls_back_to_the_small_backend() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine_with(dir.path(), |c| {
        c.verify_open = true;
        c.pipeline.verify.cascade = Some(lumen_core::config::CascadeConfig {
            model: "nli-deberta-v3-small".into(),
            low: 0.0,
            high: 1.01,
        });
    })
    .await;
    let mut body = verify_body();
    body["options"] = json!({ "assurance": "high" });
    let (status, problem) = verify_with(&engine, None, body).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{problem}");
    assert_eq!(problem["type"], "/problems/verify/backend-unavailable");
    assert!(
        problem["detail"]
            .as_str()
            .is_some_and(|d| d.contains("lumen pull nli-deberta-v3-small")),
        "{problem}"
    );
    let (status, report) = verify_as(&engine, None).await;
    assert_eq!(status, StatusCode::OK, "{report}");
    assert!(report["verifier"].get("escalation").is_none(), "{report}");
}

#[tokio::test]
async fn verify_never_falls_back_to_another_model() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine_with(dir.path(), |c| {
        c.verify_open = true;
        c.pipeline.verify.model = "nli-deberta-v3-xsmall".into();
    })
    .await;
    let (status, problem) = verify_as(&engine, None).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{problem}");
    assert_eq!(problem["type"], "/problems/verify/model-unavailable");
    assert!(
        problem["detail"]
            .as_str()
            .is_some_and(|d| d.contains("lumen pull nli-deberta-v3-xsmall")),
        "{problem}"
    );
}

#[tokio::test]
async fn exact_verify_needs_no_model_but_takes_a_permit() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine_with(dir.path(), |c| {
        c.verify_open = true;
        c.pipeline.verify.model = "nli-deberta-v3-xsmall".into();
    })
    .await;
    let exact = json!({
        "format": lumen_verify::FORMAT,
        "answer": "Each value in Rust has an owner.",
        "passages": ["Each value in Rust has an owner. Ownership moves on assignment."],
        "options": { "assurance": "exact" }
    });
    let body = exact.to_string().into_bytes();
    let (status, _, report) = verify_raw(&engine, body.clone()).await;
    assert_eq!(status, StatusCode::OK, "{report}");
    assert_eq!(report["status"], "supported");
    assert_eq!(report["verifier"]["backend"], "exact");
    assert_eq!(report["verifier"]["assurance"], "exact");
    let (status, _, problem) = verify_raw(&engine, verify_body().to_string().into_bytes()).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{problem}");
    assert_eq!(problem["type"], "/problems/verify/model-unavailable");
    let held = engine
        .verify_permits
        .clone()
        .acquire_many_owned(2)
        .await
        .unwrap();
    let (status, _, problem) = verify_raw(&engine, body).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{problem}");
    assert_eq!(problem["type"], "/problems/verify/busy");
    drop(held);
}

async fn verify_raw(engine: &Arc<Engine>, body: Vec<u8>) -> (StatusCode, Option<String>, Value) {
    let app = lumen_server::api::router(engine.clone());
    let request = Request::post("/v1/verify")
        .header("content-type", "application/json")
        .body(Body::from(body))
        .unwrap();
    let response = app.oneshot(request).await.unwrap();
    let status = response.status();
    let retry = response
        .headers()
        .get("retry-after")
        .and_then(|v| v.to_str().ok())
        .map(String::from);
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .unwrap();
    (
        status,
        retry,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

#[tokio::test]
async fn verify_rejects_oversized_bodies_and_bursts() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine_with(dir.path(), |c| c.verify_open = true).await;
    let (status, _, problem) = verify_raw(&engine, vec![b' '; 9 * 1024 * 1024]).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE, "{problem}");
    assert_eq!(problem["type"], "/problems/verify/too-large");
    let (status, _, problem) = verify_raw(&engine, b"{\"answer\": 1}".to_vec()).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{problem}");
    assert_eq!(problem["type"], "/problems/verify/invalid-request");
    let held = engine
        .verify_permits
        .clone()
        .acquire_many_owned(2)
        .await
        .unwrap();
    let (status, retry, problem) =
        verify_raw(&engine, verify_body().to_string().into_bytes()).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{problem}");
    assert_eq!(problem["type"], "/problems/verify/busy");
    assert_eq!(retry.as_deref(), Some("1"));
    drop(held);
    let (status, _, report) = verify_raw(&engine, verify_body().to_string().into_bytes()).await;
    assert_eq!(status, StatusCode::OK, "{report}");
    assert_eq!(report["verifier"]["backend"], "lexical");
    assert!(report["verifier"].get("assurance").is_none(), "{report}");
    assert_eq!(report["verifier"]["backend_sha256"], Value::Null);
}

fn certified_run(root: &std::path::Path) -> lumen_certify::CertificateFile {
    let trial = lumen_certify::Trial {
        preset: lumen_certify::Preset::named("certified").unwrap(),
        answers: 1000,
        unsupported: 0.0,
        misses: [0.0, 0.0],
        seed: 11,
    };
    lumen_certify::run_trial(root, &trial).unwrap();
    lumen_certify::CertificateFile::load(&root.join("certificate.json")).unwrap()
}

async fn open_engine(dir: &std::path::Path) -> Arc<Engine> {
    engine_with(dir, |c| c.verify_open = true).await
}

#[tokio::test]
async fn certify_routes_need_a_mounted_run() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let (status, problem) = call_json(&engine, "GET", "/v1/certify/items?reviewer=ana", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{problem}");
    assert_eq!(
        problem["type"]
            .as_str()
            .map(|t| t.ends_with("certify/no-run")),
        Some(true),
        "{problem}"
    );
}

#[tokio::test]
async fn a_reviewer_reads_blind_items_and_saves_labels() {
    let dir = tempfile::tempdir().unwrap();
    let run = tempfile::tempdir().unwrap();
    certified_run(run.path());
    let engine = engine(dir.path()).await;
    let mount = lumen_server::certify::Mount {
        run: Some(run.path().to_path_buf()),
        ..Default::default()
    };
    lumen_server::certify::mount(&engine, mount).await.unwrap();

    let (status, ana) = call_json(&engine, "GET", "/v1/certify/items?reviewer=ana", None).await;
    assert_eq!(status, StatusCode::OK, "{ana}");
    let items = ana["items"].as_array().unwrap();
    assert!(!items.is_empty());
    let text = ana["items"].to_string();
    for hidden in ["verdict", "score", "tier", "control"] {
        assert!(!text.contains(&format!("\"{hidden}\"")), "{hidden} leaked");
    }
    let (_, ben) = call_json(&engine, "GET", "/v1/certify/items?reviewer=ben", None).await;
    assert_ne!(ana["items"][0]["id"], ben["items"][0]["id"]);

    let first = items[0]["id"].as_str().unwrap();
    let labels = json!({
        "format": ana["labels"]["format"],
        "reviewer": "ana",
        "items": { first: { "flagged": [0], "seconds": 4.5 } }
    });
    let (status, _) = call(
        &engine,
        "PUT",
        "/v1/certify/labels/ana",
        Some(labels.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, again) = call_json(&engine, "GET", "/v1/certify/items?reviewer=ana", None).await;
    assert_eq!(again["labels"], labels);
    let (_, still_blank) = call_json(&engine, "GET", "/v1/certify/items?reviewer=ben", None).await;
    assert_eq!(still_blank["labels"]["items"], json!({}));

    let (status, problem) = call_json(&engine, "PUT", "/v1/certify/labels/ben", Some(labels)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{problem}");
    let (status, problem) =
        call_json(&engine, "GET", "/v1/certify/items?reviewer=Ana%20B", None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{problem}");
}

#[tokio::test]
async fn a_certificate_refuses_another_assurance_with_409() {
    let dir = tempfile::tempdir().unwrap();
    let run = tempfile::tempdir().unwrap();
    let file = certified_run(run.path());
    let engine = open_engine(dir.path()).await;
    let mut certification = lumen_server::certify::Certification::default();
    certification.enforcer =
        Some(lumen_certify::Enforcer::new(file.clone(), &file.binding).unwrap());
    assert!(engine.certification.set(certification).is_ok());
    let mut body = verify_body();
    body["options"] = json!({ "assurance": "high" });
    let (status, problem) = verify_with(&engine, None, body).await;
    assert_eq!(status, StatusCode::CONFLICT, "{problem}");
    assert_eq!(
        problem["type"]
            .as_str()
            .map(|t| t.ends_with("verify/certificate-stale")),
        Some(true),
        "{problem}"
    );
}

#[tokio::test]
async fn a_certificate_from_another_configuration_does_not_mount() {
    let dir = tempfile::tempdir().unwrap();
    let run = tempfile::tempdir().unwrap();
    certified_run(run.path());
    let engine = open_engine(dir.path()).await;
    let mount = lumen_server::certify::Mount {
        certificate: Some(run.path().join("certificate.json")),
        ..Default::default()
    };
    let refused = lumen_server::certify::mount(&engine, mount)
        .await
        .unwrap_err();
    assert!(
        matches!(
            refused,
            lumen_server::certify::MountError::Certify(lumen_certify::CertifyError::Refused { .. })
        ),
        "{refused:?}"
    );
    assert!(engine.certification.get().is_none());
}

#[tokio::test]
async fn record_appends_one_line_per_verified_answer() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("record.jsonl");
    let engine = open_engine(dir.path()).await;
    let mount = lumen_server::certify::Mount {
        record: Some(log.clone()),
        ..Default::default()
    };
    lumen_server::certify::mount(&engine, mount).await.unwrap();
    for _ in 0..2 {
        let (status, report) = verify_as(&engine, None).await;
        assert_eq!(status, StatusCode::OK, "{report}");
    }
    let lines: Vec<lumen_certify::RecordLine> = lumen_certify::read_jsonl(&log).unwrap();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0].format, lumen_certify::RECORD_FORMAT);
    assert_eq!(lines[0].request.answer, "Each value in Rust has an owner.");
    assert_ne!(lines[0].id, lines[1].id);
}

fn alarmed_monitor(run: &std::path::Path, stream: &std::path::Path) -> std::path::PathBuf {
    let trial = lumen_certify::Trial {
        preset: lumen_certify::Preset::named("certified").unwrap(),
        answers: 1000,
        unsupported: 0.5,
        misses: [0.0, 0.0],
        seed: 61,
    };
    lumen_certify::run_trial(stream, &trial).unwrap();
    let batch = lumen_certify::RunDir::new(stream);
    let key_path = batch.path("key.json");
    let mut key: lumen_certify::Key = lumen_certify::read_json(&key_path).unwrap();
    for entry in &mut key.entries {
        match entry {
            lumen_certify::KeyEntry::Answer { request, .. }
            | lumen_certify::KeyEntry::Control { request, .. } => {
                *request = format!("stream-{request}");
            }
        }
    }
    lumen_certify::write_json(&key_path, &key).unwrap();
    let certificate =
        lumen_certify::CertificateFile::load(&run.join(lumen_certify::CERTIFICATE_FILE)).unwrap();
    let now = lumen_core::now_ms();
    let mut monitor = lumen_certify::Monitor::init(&certificate, 100.0, now).unwrap();
    monitor
        .add(&lumen_certify::RunDir::new(run), &batch, now)
        .unwrap();
    assert!(monitor.alarm.is_some());
    let path = run.join(lumen_certify::MONITOR_FILE);
    monitor.save(&path).unwrap();
    path
}

fn exact_body() -> Value {
    let mut body = verify_body();
    body["options"] = json!({ "assurance": "exact" });
    body["passages"] = json!(["Each value in Rust has an owner. The owner drops the value."]);
    body
}

async fn watched_engine(
    dir: &std::path::Path,
    run: &std::path::Path,
    stream: &std::path::Path,
    on_alarm: lumen_certify::OnAlarm,
) -> Arc<Engine> {
    let mut file = certified_run(run);
    let monitor = alarmed_monitor(run, stream);
    file.binding.assurance = Some("exact".into());
    let engine = open_engine(dir).await;
    let mut certification = lumen_server::certify::Certification::default();
    certification.monitor =
        Some(lumen_server::certify::Monitored::open(monitor, &file, on_alarm).unwrap());
    certification.enforcer =
        Some(lumen_certify::Enforcer::new(file.clone(), &file.binding).unwrap());
    assert!(engine.certification.set(certification).is_ok());
    engine
}

#[tokio::test]
async fn an_alarmed_monitor_applies_each_action_on_verify() {
    for (action, text, released) in [
        (lumen_certify::OnAlarm::Abstain, false, false),
        (lumen_certify::OnAlarm::Exact, true, false),
        (lumen_certify::OnAlarm::Annotate, true, true),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let run = tempfile::tempdir().unwrap();
        let stream = tempfile::tempdir().unwrap();
        let engine = watched_engine(dir.path(), run.path(), stream.path(), action).await;
        let (status, report) = verify_with(&engine, None, exact_body()).await;
        assert_eq!(status, StatusCode::OK, "{report}");
        let certificate = &report["certificate"];
        assert_eq!(certificate["monitor"]["state"], "alarm", "{report}");
        assert_eq!(certificate["monitor"]["action"], action.name(), "{report}");
        assert_eq!(certificate["released"], released, "{action}: {report}");
        assert_eq!(
            report["verified_text"]
                .as_str()
                .is_some_and(|t| !t.is_empty()),
            text,
            "{action}: {report}"
        );
    }
}

#[tokio::test]
async fn the_server_reloads_a_changed_monitor_and_exports_its_gauges() {
    let dir = tempfile::tempdir().unwrap();
    let run = tempfile::tempdir().unwrap();
    let stream = tempfile::tempdir().unwrap();
    let engine = watched_engine(
        dir.path(),
        run.path(),
        stream.path(),
        lumen_certify::OnAlarm::Abstain,
    )
    .await;
    let (_, body) = call(&engine, "GET", "/metrics", None).await;
    let text = String::from_utf8_lossy(&body).to_string();
    for gauge in [
        "lumen_monitor_state 2",
        "lumen_monitor_labels ",
        "lumen_monitor_flagged ",
        "lumen_monitor_e_value ",
        "lumen_monitor_alarm_e_value ",
        "lumen_monitor_null_mean ",
        "lumen_monitor_window ",
        "lumen_monitor_label_rate 100",
    ] {
        assert!(text.contains(gauge), "{gauge} missing in {text}");
    }

    let path = run.path().join(lumen_certify::MONITOR_FILE);
    let certificate =
        lumen_certify::CertificateFile::load(&run.path().join(lumen_certify::CERTIFICATE_FILE))
            .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    lumen_certify::Monitor::init(&certificate, 50.0, lumen_core::now_ms())
        .unwrap()
        .save(&path)
        .unwrap();
    let (status, report) = verify_with(&engine, None, exact_body()).await;
    assert_eq!(status, StatusCode::OK, "{report}");
    assert_eq!(
        report["certificate"]["monitor"]["state"], "unmonitored",
        "{report}"
    );
    let (_, body) = call(&engine, "GET", "/metrics", None).await;
    let text = String::from_utf8_lossy(&body).to_string();
    assert!(text.contains("lumen_monitor_state 0"), "{text}");
    assert!(text.contains("lumen_monitor_label_rate 50"), "{text}");
}

#[tokio::test]
async fn a_certificate_without_a_monitor_reports_unmonitored() {
    let dir = tempfile::tempdir().unwrap();
    let run = tempfile::tempdir().unwrap();
    let mut file = certified_run(run.path());
    file.binding.assurance = Some("exact".into());
    let engine = open_engine(dir.path()).await;
    let mut certification = lumen_server::certify::Certification::default();
    certification.enforcer =
        Some(lumen_certify::Enforcer::new(file.clone(), &file.binding).unwrap());
    assert!(engine.certification.set(certification).is_ok());
    let (status, report) = verify_with(&engine, None, exact_body()).await;
    assert_eq!(status, StatusCode::OK, "{report}");
    assert_eq!(report["certificate"]["monitor"]["state"], "unmonitored");
    let (_, body) = call(&engine, "GET", "/metrics", None).await;
    let text = String::from_utf8_lossy(&body).to_string();
    assert!(text.contains("lumen_monitor_state 0"), "{text}");
    assert!(!text.contains("lumen_monitor_labels"), "{text}");
}

#[tokio::test]
async fn an_unknown_api_key_names_the_command_that_makes_one() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let (status, problem) = verify_as(&engine, Some("lk_not_a_real_key")).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{problem}");
    let detail = problem["detail"].as_str().unwrap();
    assert!(detail.contains("unknown or revoked API key"), "{detail}");
    assert!(detail.contains("lumen key create <name>"), "{detail}");
    let fix = format!("{}#wrong-token", lumen_core::TROUBLESHOOTING);
    assert!(detail.contains(&fix), "{detail}");
}

#[tokio::test]
async fn changes_through_the_api_are_audited() {
    use lumen_store::Role;
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let editor = key_as(&engine, "auditor-editor", &["*"], Some(Role::Editor));
    let reader = key_as(&engine, "auditor-reader", &["*"], Some(Role::Reader));
    let admin = key_in(&engine, "auditor-admin", &["*"]);
    let editor_id = engine
        .store
        .api_keys()
        .unwrap()
        .into_iter()
        .find(|k| k.name == "auditor-editor")
        .unwrap()
        .id;

    let (status, _) = call_as(&engine, &editor, "GET", "/v1/collections", None).await;
    assert_eq!(status, StatusCode::OK);
    let create = json!({ "name": "audited" });
    let (status, _) = call_as(&engine, &editor, "POST", "/v1/collections", Some(create)).await;
    assert!(status.is_success(), "{status}");
    let (status, _) = call_as(
        &engine,
        &reader,
        "POST",
        "/v1/collections",
        Some(json!({ "name": "refused" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, denied) = call_as(&engine, &reader, "GET", "/v1/audit", None).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{denied}");
    let (status, events) = call_as(&engine, &admin, "GET", "/v1/audit?limit=10", None).await;
    assert_eq!(status, StatusCode::OK, "{events}");
    let events = events.as_array().unwrap();
    assert_eq!(events.len(), 2, "{events:?}");
    assert_eq!(events[0]["status"], 403);
    assert_eq!(events[1]["actor"], editor_id.as_str());
    assert_eq!(events[1]["method"], "POST");
    assert_eq!(events[1]["path"], "/v1/collections");
    assert!(events.iter().all(|e| e["method"] != "GET"));

    let call = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": { "name": "list_collections", "arguments": {} } });
    let (status, _) = call_as(&engine, &editor, "POST", "/mcp", Some(call)).await;
    assert_eq!(status, StatusCode::OK);
    let (_, events) = call_as(&engine, &admin, "GET", "/v1/audit?limit=1", None).await;
    assert_eq!(events[0]["path"], "/mcp#list_collections");
}

#[tokio::test]
async fn requests_that_would_be_half_ignored_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let refused = [
        (
            "POST",
            "/v1/collections/docs/ingest",
            json!({ "source": "a", "urls": ["https://example.com"] }),
            "not both",
        ),
        (
            "PUT",
            "/v1/experiments",
            json!({
                "experiment": { "id": "mine", "name": "mine", "stage": "dev", "data_source": "local", "created_at": 0 },
                "results": [{ "id": "r", "experiment_id": "theirs", "config_name": "c", "config": {},
                    "metrics": {}, "intervals": {}, "created_at": 0 }]
            }),
            "names experiment theirs",
        ),
        (
            "POST",
            "/v1/eval-sets",
            json!({ "collection": "docs", "name": " " }),
            "eval set name is empty",
        ),
    ];
    for (method, uri, body, why) in refused {
        let (status, problem) = call_json(&engine, method, uri, Some(body)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{uri}: {problem}");
        assert!(
            problem["detail"].as_str().unwrap().contains(why),
            "{uri}: {problem}"
        );
    }
    assert!(engine.store.experiments().unwrap().is_empty());
    let admin = key_in(&engine, "admin", &["*"]);
    let body = Some(json!({ "name": "  " }));
    let (status, problem) = call_as(&engine, &admin, "POST", "/v1/keys", body).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{problem}");
    assert!(
        problem["detail"]
            .as_str()
            .unwrap()
            .contains("key name is empty"),
        "{problem}"
    );
}

#[tokio::test]
async fn mcp_refuses_what_it_cannot_act_on() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    for body in [json!(5), json!([])] {
        let (status, reply) = call_json(&engine, "POST", "/mcp", Some(body.clone())).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(reply["error"]["code"], -32600, "{body}: {reply}");
    }
    let note = json!([{ "jsonrpc": "2.0", "method": "notifications/initialized" }]);
    let (status, _) = call(&engine, "POST", "/mcp", Some(note)).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let span = mcp_tool(&engine, "get_source", json!({ "document_id": "d" })).await;
    assert_eq!(span["result"]["isError"], true, "{span}");
    assert!(
        span["result"]["structuredContent"]["error"]
            .as_str()
            .unwrap()
            .contains("`start` is required"),
        "{span}"
    );
    let both = json!({ "collection": "docs", "source": "a", "urls": ["https://example.com"] });
    let indexed = mcp_tool(&engine, "index_source", both).await;
    assert!(
        indexed["result"]["structuredContent"]["error"]
            .as_str()
            .unwrap()
            .contains("not both"),
        "{indexed}"
    );
}

#[tokio::test]
async fn an_unknown_openai_model_is_refused_instead_of_answered_from_docs() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let chat = json!({ "model": "handbook", "messages": [{ "role": "user", "content": "q" }] });
    let (status, body) = call_json(&engine, "POST", "/v1/chat/completions", Some(chat)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(
        body["detail"]
            .as_str()
            .unwrap()
            .contains("lumen/<collection>"),
        "{body}"
    );
}

#[tokio::test]
async fn an_ingest_that_fails_marks_its_index_failed() {
    let dir = tempfile::tempdir().unwrap();
    let e = engine(dir.path()).await;
    let collection = e
        .store
        .create_collection("docs", LlmPolicy::LocalOnly)
        .unwrap();
    let pipeline = e.pipeline(None).unwrap();
    let broken = Loaded {
        docs: Box::new(std::iter::from_fn(|| panic!("the source broke"))),
        ..Default::default()
    };
    e.ingest(&collection, broken, &pipeline, |_, _| {})
        .await
        .unwrap_err();
    let indexes = e.store.indexes(&collection.id).unwrap();
    assert_eq!(indexes.len(), 1);
    assert_eq!(indexes[0].status, IndexStatus::Failed);
}

#[tokio::test]
async fn a_build_that_dies_is_interrupted_not_left_running() {
    let dir = tempfile::tempdir().unwrap();
    let e = engine(dir.path()).await;
    let collection = e
        .store
        .create_collection("docs", LlmPolicy::LocalOnly)
        .unwrap();
    let pipeline = e.pipeline(None).unwrap();
    let (job, _) = e
        .start_ingest(collection.clone(), pipeline.clone(), None, |_| async {
            if true {
                panic!("the fetch died");
            }
            Ok(Loaded::default())
        })
        .unwrap();
    for _ in 0..200 {
        let status = e.store.job(&job.id).unwrap().unwrap().status;
        if status != "running" && status != "queued" {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert_eq!(e.store.job(&job.id).unwrap().unwrap().status, "interrupted");
    let reply = mcp_tool(&e, "job_status", json!({ "job_id": job.id })).await;
    assert!(reply.to_string().contains("interrupted"), "{reply}");

    let loaded = Loaded {
        docs: Box::new(std::iter::once(Ok(SourceDoc {
            uri: "a.md".into(),
            title: "a".into(),
            kind: DocKind::Markdown,
            language: None,
            text: "A page.".into(),
        }))),
        total: 1,
        ..Default::default()
    };
    let (engine, target) = (e.clone(), collection.clone());
    let task = tokio::spawn(async move {
        engine
            .ingest(&target, loaded, &pipeline, |_, _| panic!("died mid build"))
            .await
    });
    assert!(task.await.is_err());
    let indexes = e.store.indexes(&collection.id).unwrap();
    assert_eq!(indexes[0].status, IndexStatus::Interrupted);
}

async fn claims_written(engine: &Engine, id: &str) -> Vec<lumen_store::ClaimRecord> {
    for _ in 0..400 {
        let claims = engine.store.claims_for_trace(id).unwrap();
        if !claims.is_empty() {
            return claims;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    panic!("no claim rows for trace {id} within 10 s");
}

#[tokio::test]
async fn every_checked_sentence_of_an_answer_becomes_a_claim_row() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let (status, bytes) = call(&engine, "POST", "/v1/query", Some(json!({ "collection": "docs", "query": "What happens when the owner goes out of scope?", "stream": true }))).await;
    assert_eq!(status, StatusCode::OK);
    let events = sse_events(&bytes);
    let checked = events.iter().filter(|e| e["type"] == "claim_check").count();
    let trace_id = events.last().unwrap()["trace_id"].as_str().unwrap();
    let claims = claims_written(&engine, trace_id).await;
    assert_eq!(claims.len(), checked);
    for claim in &claims {
        assert_eq!(
            claim.id,
            lumen_store::claim_id(trace_id, claim.sentence_index)
        );
        assert_eq!(claim.backend, "lexical");
        assert!(
            claim
                .model_id
                .starts_with("verifier:lexical;embedder:hash-256"),
            "{}",
            claim.model_id
        );
        assert_eq!(claim.audit_p, 0.02);
        assert!((0.0..=1.0).contains(&claim.active_p));
        assert!(claim.collection_id.is_some());
    }

    let (status, trace) = call_json(&engine, "GET", &format!("/v1/traces/{trace_id}"), None).await;
    assert_eq!(status, StatusCode::OK, "{trace}");
    assert_eq!(trace["claim_rows"].as_array().unwrap().len(), checked);
    assert!(engine.store.signals_for_trace(trace_id).unwrap().is_empty());

    let (status, feedback) = call_json(
        &engine,
        "POST",
        "/v1/feedback",
        Some(json!({ "trace_id": trace_id, "verdict": "wrong" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{feedback}");
    assert_eq!(feedback["verdict"], "wrong");
    let signals = engine.store.signals_for_trace(trace_id).unwrap();
    assert_eq!(signals.len(), claims.len());
    assert!(signals.iter().all(|s| s.kind == "nominated"));
    for (after, before) in engine
        .store
        .claims_for_trace(trace_id)
        .unwrap()
        .iter()
        .zip(&claims)
    {
        assert!(
            after.active_p > before.active_p,
            "{} {}",
            after.active_p,
            before.active_p
        );
    }
}

#[tokio::test]
async fn verify_requests_leave_claim_rows() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine_with(dir.path(), |c| {
        c.verify_open = true;
        c.sampling.audit_p = 1.0;
    })
    .await;
    let (status, report) = verify_as(&engine, None).await;
    assert_eq!(status, StatusCode::OK, "{report}");
    let mut traces = Vec::new();
    for _ in 0..400 {
        traces = engine.store.traces(None, 10).unwrap();
        if !traces.is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    assert_eq!(traces[0].kind, "verify");
    let claims = claims_written(&engine, &traces[0].id).await;
    assert_eq!(claims.len(), report["sentences"].as_array().unwrap().len());
    assert_eq!(claims[0].backend, "lexical");
    assert_eq!(claims[0].audit_p, 1.0);
    assert!(claims[0].audit_drawn());
    assert!(!claims[0].evidence.is_empty());
}

#[tokio::test]
async fn capture_verify_off_stores_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine_with(dir.path(), |c| {
        c.verify_open = true;
        c.capture_verify = false;
    })
    .await;
    let (status, report) = verify_as(&engine, None).await;
    assert_eq!(status, StatusCode::OK, "{report}");
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert!(engine.store.traces(None, 10).unwrap().is_empty());
}

#[tokio::test]
async fn old_verify_traces_are_pruned_at_start_unless_retention_is_off() {
    for (retention_days, kept) in [(0, true), (90, false)] {
        let dir = tempfile::tempdir().unwrap();
        let old: lumen_store::TraceRecord = serde_json::from_value(json!({
            "id": "old", "collection_id": null, "index_id": null, "kind": "verify",
            "origin": "api", "query": "", "answer": null, "abstained": false,
            "confidence": null, "coverage": null, "top_score": null, "generator": null,
            "timings": lumen_core::events::StageTimings::default(), "hits": [],
            "sources": [], "claims": [], "abstain": null, "status": null,
            "shown_answer": null, "created_at": 1
        }))
        .unwrap();
        let store = lumen_store::Store::open(&dir.path().join("lumen.db")).unwrap();
        store.insert_trace(&old).unwrap();
        drop(store);
        let engine = engine_with(dir.path(), |c| c.retention_days = retention_days).await;
        assert_eq!(engine.store.trace("old").unwrap().is_some(), kept);
    }
}

fn captured_trace(
    engine: &Engine,
    collection: Option<&str>,
) -> (String, Vec<lumen_store::ClaimRecord>) {
    let (trace, claims) = drafted_trace(collection);
    engine
        .store
        .insert_trace_with_claims(&trace, &claims)
        .unwrap();
    (trace.id, claims)
}

fn drafted_trace(
    collection: Option<&str>,
) -> (lumen_store::TraceRecord, Vec<lumen_store::ClaimRecord>) {
    let request: lumen_verify::Request = serde_json::from_value(json!({
        "format": lumen_verify::FORMAT,
        "answer": "Each value in Rust has an owner. Rust has no garbage collector.",
        "passages": ["Each value in Rust has an owner. There can only be one owner at a time."],
        "options": { "assurance": "exact" }
    }))
    .unwrap();
    let report =
        lumen_verify::check::check_exact(&request, &lumen_verify::Limits::default()).unwrap();
    let sampling = lumen_store::Sampling::default();
    let (mut trace, mut claims) = lumen_server::capture::verify_trace(
        "t-claims".into(),
        "proxy",
        &request,
        &report,
        &[],
        &sampling,
    );
    trace.collection_id = collection.map(String::from);
    for claim in &mut claims {
        claim.collection_id = collection.map(String::from);
    }
    (trace, claims)
}

#[tokio::test]
async fn claim_feedback_lands_in_the_capture_tables_the_review_queue_reads() {
    use lumen_store::Role;
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let docs = engine.collection("docs").unwrap().id;
    let (trace, claims) = captured_trace(&engine, Some(&docs));
    assert!(claims.len() >= 2, "{claims:?}");
    let before = claims[1].active_p;
    let owner = key_as(&engine, "owner", &["*"], Some(Role::Reader));
    let body = json!({ "trace_id": trace, "claims": [
        { "index": 0, "verdict": "confirm" },
        { "claim_id": claims[1].id, "verdict": "dispute" }
    ] });
    let (status, reply) = call_as(&engine, &owner, "POST", "/v1/feedback/claims", Some(body)).await;
    assert_eq!(status, StatusCode::CREATED, "{reply}");
    assert_eq!(reply["recorded"].as_array().unwrap().len(), 2);
    let signals = engine.store.signals_for_trace(&trace).unwrap();
    let kinds = |claim: &str| -> Vec<String> {
        let mut kinds: Vec<String> = signals
            .iter()
            .filter(|s| s.claim_id.as_deref() == Some(claim))
            .map(|s| s.kind.clone())
            .collect();
        kinds.sort();
        kinds
    };
    assert_eq!(kinds(&claims[0].id), [lumen_store::APP_CONFIRM]);
    assert_eq!(
        kinds(&claims[1].id),
        [lumen_store::APP_DISPUTE, lumen_store::NOMINATED]
    );
    let after = engine.store.claim(&claims[1].id).unwrap().unwrap().active_p;
    assert!(after >= before, "{after} < {before}");
    assert!(
        after >= 0.1,
        "a disputed claim must be queued for review: {after}"
    );
}

#[tokio::test]
async fn claim_feedback_checks_the_key_the_trace_and_the_claim() {
    use lumen_store::Role;
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let (trace, _) = captured_trace(&engine, None);
    let owner = key_as(&engine, "owner", &["*"], Some(Role::Reader));
    let outsider = key_as(&engine, "outsider", &["other"], Some(Role::Reader));
    let ok = json!({ "trace_id": trace, "claims": [{ "index": 0, "verdict": "confirm" }] });

    let (status, _) = call(&engine, "POST", "/v1/feedback/claims", Some(ok.clone())).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = call_as(
        &engine,
        "no-such-key",
        "POST",
        "/v1/feedback/claims",
        Some(ok.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = call_as(&engine, &outsider, "POST", "/v1/feedback/claims", Some(ok)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    for (body, want) in [
        (
            json!({ "trace_id": "missing", "claims": [{ "index": 0, "verdict": "confirm" }] }),
            StatusCode::NOT_FOUND,
        ),
        (
            json!({ "trace_id": trace, "claims": [{ "index": 99, "verdict": "confirm" }] }),
            StatusCode::NOT_FOUND,
        ),
        (
            json!({ "trace_id": trace, "claims": [{ "index": 0, "verdict": "maybe" }] }),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({ "trace_id": trace, "claims": [{ "verdict": "confirm" }] }),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({ "trace_id": trace, "claims": [] }),
            StatusCode::BAD_REQUEST,
        ),
    ] {
        let (status, problem) =
            call_as(&engine, &owner, "POST", "/v1/feedback/claims", Some(body)).await;
        assert_eq!(status, want, "{problem}");
    }
    assert!(engine.store.signals_for_trace(&trace).unwrap().is_empty());
}

async fn asked(engine: &Arc<Engine>, question: &str) -> (Vec<Value>, Value) {
    let (status, events) = call_json(
        engine,
        "POST",
        "/v1/query",
        Some(json!({ "collection": "docs", "query": question, "stream": false })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{events}");
    let events = events.as_array().unwrap().clone();
    let checks = events
        .iter()
        .filter(|e| e["type"] == "claim_check")
        .cloned()
        .collect();
    let done = events.iter().find(|e| e["type"] == "done").unwrap().clone();
    trace_written(engine, done["trace_id"].as_str().unwrap()).await;
    (checks, done)
}

fn sql(dir: &std::path::Path, statement: &str, values: &[&dyn rusqlite::ToSql]) {
    rusqlite::Connection::open(dir.join("lumen.db"))
        .unwrap()
        .execute(statement, values)
        .unwrap();
}

#[tokio::test]
async fn a_remembered_verdict_is_served_and_marked_only_once_its_gate_passes() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let question = "What happens when the owner goes out of scope?";
    let (first, done) = asked(&engine, question).await;
    let claims = engine
        .store
        .claims_for_trace(done["trace_id"].as_str().unwrap())
        .unwrap();
    let target = claims
        .iter()
        .find(|c| c.verdict == "supported" && !c.evidence.is_empty())
        .expect("a supported claim with evidence");
    let index = target.sentence_index;
    assert!(first.iter().all(|c| c["memory"].is_null()));
    sql(
        dir.path(),
        "INSERT INTO claim_labels (claim_id, status, supported, posterior, pessimistic, votes,
         blind_votes, champion_supported, run_id, updated_at)
         VALUES (?1, 'trusted', 0, 0.0, 0.999, 1, 1, NULL, 'r', 1)",
        &[&target.id],
    );
    let scope = format!("collection:{}", target.collection_id.clone().unwrap());
    sql(
        dir.path(),
        "INSERT INTO memory_gates (scope, applies, wins, losses, e_value, switches, updated_at)
         VALUES (?1, 0, 0, 0, 1.0, 0, 1)",
        &[&scope],
    );
    let check_of = |checks: &[Value]| {
        checks
            .iter()
            .find(|c| c["sentence_index"] == index)
            .unwrap()
            .clone()
    };
    let (shadow, done) = asked(&engine, question).await;
    assert_eq!(check_of(&shadow)["verdict"], "supported");
    assert!(check_of(&shadow)["memory"].is_null());
    let row = engine
        .store
        .claims_for_trace(done["trace_id"].as_str().unwrap())
        .unwrap()
        .into_iter()
        .find(|c| c.sentence_index == index)
        .unwrap();
    assert_eq!(row.artefacts["memory"]["applied"], false);
    assert_eq!(row.artefacts["memory"]["effect"], "tightens");
    sql(
        dir.path(),
        "UPDATE memory_gates SET applies = 1 WHERE scope = ?1",
        &[&scope],
    );
    let (served, done) = asked(&engine, question).await;
    let check = check_of(&served);
    assert_eq!(check["verdict"], "unsupported", "{check}");
    assert_eq!(check["memory"]["supported"], false);
    assert_eq!(check["memory"]["checker"], "supported");
    assert_eq!(check["memory"]["claim_id"], target.id.as_str());
    assert_eq!(check["score"], check_of(&first)["score"]);
    let row = engine
        .store
        .claims_for_trace(done["trace_id"].as_str().unwrap())
        .unwrap()
        .into_iter()
        .find(|c| c.sentence_index == index)
        .unwrap();
    assert_eq!(row.verdict, "supported");
    assert_eq!(row.artefacts["memory"]["applied"], true);
    assert!(
        (row.audit_p - 2.0 * row.artefacts["memory"]["audit_p"].as_f64().unwrap()).abs() < 1e-12
    );

    let off = tempfile::tempdir().unwrap();
    let plain = engine_with(off.path(), |c| c.consolidation.serve_memory = false).await;
    let (_, done) = asked(&plain, question).await;
    let id = plain
        .store
        .claims_for_trace(done["trace_id"].as_str().unwrap())
        .unwrap()
        .into_iter()
        .find(|c| c.sentence_index == index)
        .unwrap()
        .id;
    sql(
        off.path(),
        "INSERT INTO claim_labels (claim_id, status, supported, posterior, pessimistic, votes,
         blind_votes, champion_supported, run_id, updated_at)
         VALUES (?1, 'trusted', 0, 0.0, 0.999, 1, 1, NULL, 'r', 1)",
        &[&id],
    );
    let scope = format!(
        "collection:{}",
        plain.store.collection("docs").unwrap().unwrap().id
    );
    sql(
        off.path(),
        "INSERT INTO memory_gates (scope, applies, wins, losses, e_value, switches, updated_at)
         VALUES (?1, 1, 8, 0, 1.0, 1, 1)",
        &[&scope],
    );
    let (kept, _) = asked(&plain, question).await;
    assert_eq!(check_of(&kept)["verdict"], "supported");
}

#[tokio::test]
async fn verify_ignores_a_remembered_verdict() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine_with(dir.path(), |c| {
        c.verify_open = true;
        c.sampling.audit_p = 1.0;
    })
    .await;
    let (status, before) = verify_as(&engine, None).await;
    assert_eq!(status, StatusCode::OK, "{before}");
    let mut traces = Vec::new();
    for _ in 0..400 {
        traces = engine.store.traces(None, 10).unwrap();
        if !traces.is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    let claims = claims_written(&engine, &traces[0].id).await;
    let target = &claims[0];
    sql(
        dir.path(),
        "INSERT INTO claim_labels (claim_id, status, supported, posterior, pessimistic, votes,
         blind_votes, champion_supported, run_id, updated_at)
         VALUES (?1, 'trusted', ?2, 0.0, 0.999, 1, 1, NULL, 'r', 1)",
        &[&target.id, &i64::from(target.verdict != "supported")],
    );
    let scope = "deployment";
    sql(
        dir.path(),
        "INSERT INTO memory_gates (scope, applies, wins, losses, e_value, switches, updated_at)
         VALUES (?1, 1, 8, 0, 1.0, 1, 1)",
        &[&scope],
    );
    let (status, after) = verify_as(&engine, None).await;
    assert_eq!(status, StatusCode::OK, "{after}");
    assert_eq!(after["sentences"], before["sentences"]);
}

fn broken_judge(dir: &std::path::Path) {
    let backend = dir.join("models").join("backends").join("broken-judge");
    std::fs::create_dir_all(&backend).unwrap();
    let record = json!({
        "name": "broken-judge",
        "provider": { "name": "unreachable", "base_url": "http://127.0.0.1:1/v1", "model": "none", "timeout_secs": 2 }
    });
    std::fs::write(backend.join("judge.json"), record.to_string()).unwrap();
}

async fn failed_answer(engine: &Arc<Engine>) {
    let (status, bytes) = call(engine, "POST", "/v1/query", Some(json!({ "collection": "docs", "query": "What happens when the owner goes out of scope?", "stream": true }))).await;
    assert_eq!(status, StatusCode::OK);
    let events = sse_events(&bytes);
    let error = events.iter().find(|e| e["type"] == "error");
    assert!(error.is_some(), "{events:?}");
    assert!(
        events.iter().all(|e| e["type"] != "claim_check"),
        "{events:?}"
    );
    let done = events.last().unwrap();
    assert_eq!(done["status"], "failed", "{done}");
    assert!(done["verified_answer"].is_null(), "{done}");
    let trace_id = done["trace_id"].as_str().unwrap();
    trace_written(engine, trace_id).await;
    let (status, trace) = call_json(engine, "GET", &format!("/v1/traces/{trace_id}"), None).await;
    assert_eq!(status, StatusCode::OK, "{trace}");
    assert_eq!(trace["status"], "failed", "{trace}");
    assert!(
        trace["claims"].as_array().is_none_or(Vec::is_empty),
        "{trace}"
    );
}

#[tokio::test]
async fn a_failing_checker_is_an_error_and_never_a_verdict() {
    let dir = tempfile::tempdir().unwrap();
    broken_judge(dir.path());
    let options = MockOptions {
        reply: Some("A Rust value never has two owners. [S1]".into()),
        ..MockOptions::default()
    };
    let engine = build_engine(dir.path(), options, |c| {
        c.verify_open = true;
        c.pipeline.verify.model = "broken-judge".into();
    })
    .await;
    let mut body = verify_body();
    body["answer"] = json!("A Rust value never has two owners.");
    let (status, problem) = verify_with(&engine, None, body).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{problem}");
    assert_eq!(problem["type"], "/problems/verify/backend-failed");
    failed_answer(&engine).await;
}

#[tokio::test]
async fn a_checker_that_does_not_load_is_not_replaced_by_the_lexical_one() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine_with(dir.path(), |c| {
        c.pipeline.verify.model = "no-such-verifier".into();
    })
    .await;
    assert!(
        engine
            .verifier("no-such-verifier", LlmPolicy::LocalOnly)
            .await
            .is_err()
    );
    failed_answer(&engine).await;
}

const START_SECRET: &str = "start-secret-0123456789abcdefghijklmnop";

async fn send(
    engine: &Arc<Engine>,
    method: &str,
    uri: &str,
    headers: &[(&str, &str)],
) -> (StatusCode, String) {
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json");
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let app = lumen_server::api::router(engine.clone());
    let response = app
        .oneshot(request.body(Body::from("{}")).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 64 << 20)
        .await
        .unwrap();
    (status, String::from_utf8_lossy(&bytes).into_owned())
}

async fn engine_started_with_secret(dir: &std::path::Path) -> Arc<Engine> {
    let engine = engine(dir).await;
    engine
        .start_secret
        .get_or_init(|| lumen_server::api::guard::StartSecret::new(START_SECRET).unwrap());
    engine
}

#[tokio::test]
async fn a_start_secret_closes_the_api_to_callers_without_it() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine_started_with_secret(dir.path()).await;
    let bearer = format!("Bearer {START_SECRET}");
    let local = ("host", "127.0.0.1:7700");

    let near = [
        format!("Bearer {}", &START_SECRET[1..]),
        format!("Bearer {START_SECRET}x"),
        format!("Bearer {}", START_SECRET.to_uppercase()),
        format!("Basic {START_SECRET}"),
        START_SECRET.to_string(),
    ];
    for (method, uri) in [
        ("GET", "/v1/collections"),
        ("GET", "/v1/settings"),
        ("GET", "/v1/keys"),
        ("POST", "/v1/keys"),
        ("POST", "/v1/query"),
        ("POST", "/mcp"),
        ("GET", "/v1/no-such-route"),
    ] {
        let (status, body) = send(&engine, method, uri, &[local]).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {uri} {body}");
        for wrong in &near {
            let (status, body) =
                send(&engine, method, uri, &[local, ("authorization", wrong)]).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {uri} {wrong}");
            assert!(!body.contains(START_SECRET));
        }
    }

    for uri in [
        format!("/v1/collections?secret={START_SECRET}"),
        format!("/v1/collections?access_token={START_SECRET}"),
        format!("/v1/collections?api_key={START_SECRET}"),
    ] {
        let (status, body) = send(&engine, "GET", &uri, &[local]).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{uri}");
        assert!(!body.contains(START_SECRET));
    }
    let cookie = format!("lumen.apiKey={START_SECRET}; secret={START_SECRET}");
    let (status, _) = send(
        &engine,
        "GET",
        "/v1/collections",
        &[local, ("cookie", &cookie)],
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    assert_eq!(
        send(&engine, "GET", "/health", &[local]).await.0,
        StatusCode::OK
    );
    assert!(
        !send(&engine, "GET", "/metrics", &[local])
            .await
            .1
            .contains(START_SECRET)
    );

    let with = [local, ("authorization", bearer.as_str())];
    let (status, _) = send(&engine, "GET", "/v1/collections", &with).await;
    assert_eq!(status, StatusCode::OK);
    let (status, settings) = send(&engine, "GET", "/v1/settings", &with).await;
    assert_eq!(status, StatusCode::OK);
    assert!(settings.contains("\"auth_required\":true"), "{settings}");
    assert!(!settings.contains(START_SECRET));
}

#[tokio::test]
async fn what_an_idle_desktop_window_asks_does_not_count_as_use() {
    use std::sync::atomic::Ordering;

    let dir = tempfile::tempdir().unwrap();
    let engine = engine_started_with_secret(dir.path()).await;
    let bearer = format!("Bearer {START_SECRET}");
    let with = [
        ("host", "127.0.0.1:7700"),
        ("authorization", bearer.as_str()),
    ];
    engine.last_request.store(1, Ordering::Relaxed);
    for uri in ["/v1/jobs", "/health"] {
        let (status, _) = send(&engine, "GET", uri, &with).await;
        assert_eq!(status, StatusCode::OK, "{uri}");
        assert_eq!(engine.last_request.load(Ordering::Relaxed), 1, "{uri}");
    }
    let (status, _) = send(&engine, "GET", "/v1/collections", &with).await;
    assert_eq!(status, StatusCode::OK);
    assert!(engine.last_request.load(Ordering::Relaxed) > 1);
}

#[tokio::test]
async fn a_start_secret_does_not_open_the_api_to_other_sites() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine_started_with_secret(dir.path()).await;
    let bearer = format!("Bearer {START_SECRET}");
    let auth = ("authorization", bearer.as_str());
    let local = ("host", "127.0.0.1:7700");
    let rebound = ("host", "evil.example:7700");

    for headers in [
        vec![local, ("origin", "https://evil.example"), auth],
        vec![local, ("origin", "http://127.0.0.1:8000"), auth],
        vec![local, ("origin", "null"), auth],
        vec![rebound, ("origin", "http://evil.example:7700"), auth],
        vec![rebound, auth],
        vec![rebound, ("origin", "http://evil.example:7700")],
    ] {
        let (status, _) = send(&engine, "GET", "/v1/collections", &headers).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{headers:?}");
    }
    let page = [local, ("origin", "http://127.0.0.1:7700"), auth];
    let (status, _) = send(&engine, "GET", "/v1/collections", &page).await;
    assert_eq!(status, StatusCode::OK);

    key_in(&engine, "network", &["*"]);
    let headers = [rebound, ("origin", "http://evil.example:7700")];
    let (status, _) = send(&engine, "GET", "/v1/collections", &headers).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn api_keys_keep_working_beside_a_start_secret() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine_started_with_secret(dir.path()).await;
    let admin = key_in(&engine, "admin", &["*"]);
    let reader = key_as(&engine, "reader", &["*"], Some(lumen_store::Role::Reader));

    for key in [&admin, &reader, &START_SECRET.to_string()] {
        let (status, _) = call_as(&engine, key, "GET", "/v1/collections", None).await;
        assert_eq!(status, StatusCode::OK);
    }
    let (status, _) = call_as(&engine, &reader, "GET", "/v1/keys", None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let body = Some(json!({ "name": "made-by-the-window" }));
    let (status, _) = call_as(&engine, START_SECRET, "POST", "/v1/keys", body).await;
    assert_eq!(status, StatusCode::CREATED);

    let audit = engine.store.audit_events(10, None).unwrap();
    let audit = serde_json::to_string(&audit).unwrap();
    assert!(audit.contains("\"owner\""), "{audit}");
    assert!(!audit.contains(START_SECRET));

    for key in engine.store.api_keys().unwrap() {
        engine.store.revoke_api_key(&key.id).unwrap();
    }
    let (status, _) = call_as(&engine, &admin, "GET", "/v1/collections", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = send(&engine, "GET", "/v1/collections", &[("host", "127.0.0.1")]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn without_a_start_secret_nothing_changes() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let local = ("host", "127.0.0.1:7700");
    let (status, settings) = send(&engine, "GET", "/v1/settings", &[local]).await;
    assert_eq!(status, StatusCode::OK);
    assert!(settings.contains("\"auth_required\":false"), "{settings}");
    let bearer = format!("Bearer {START_SECRET}");
    let with = [local, ("authorization", bearer.as_str())];
    let (status, body) = send(&engine, "GET", "/v1/collections", &with).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(body.contains("unknown or revoked API key"), "{body}");
}

fn key(engine: &Engine, name: &str, groups: &[&str]) -> (String, String) {
    let secret = format!("lmn_{name}");
    let groups: Vec<String> = groups.iter().map(|g| (*g).to_string()).collect();
    let stored = engine
        .store
        .insert_api_key(name, name, &hash_key(&secret), &groups, None)
        .unwrap();
    (stored.id, secret)
}

async fn listen(engine: &Arc<Engine>, secret: Option<&str>) -> BodyDataStream {
    let mut request = Request::get("/v1/events");
    if let Some(secret) = secret {
        request = request.header("authorization", format!("Bearer {secret}"));
    }
    let response = lumen_server::api::router(engine.clone())
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    response.into_body().into_data_stream()
}

async fn frame(stream: &mut BodyDataStream) -> Option<String> {
    tokio::time::timeout(std::time::Duration::from_secs(60), stream.next())
        .await
        .expect("the stream stayed silent")
        .map(|bytes| String::from_utf8(bytes.unwrap().to_vec()).unwrap())
}

async fn event(stream: &mut BodyDataStream) -> Value {
    let next = async {
        loop {
            let frame = frame(stream).await.expect("the stream ended");
            if let Some(data) = sse_events(frame.as_bytes()).pop() {
                assert!(frame.starts_with(&format!("event: {}\n", data["type"].as_str().unwrap())));
                return data;
            }
        }
    };
    tokio::time::timeout(std::time::Duration::from_secs(60), next)
        .await
        .expect("no event arrived")
}

async fn resync(stream: &mut BodyDataStream) {
    assert_eq!(event(stream).await, json!({ "type": "resync" }));
}

fn job_in(collection_id: Option<&str>, job_id: &str) -> AppEvent {
    AppEvent::Job {
        job_id: job_id.into(),
        kind: "ingest".into(),
        collection_id: collection_id.map(String::from),
        status: "running".into(),
        progress: 0.5,
    }
}

async fn statuses(stream: &mut BodyDataStream, job_id: &str, last: &str) -> Vec<Value> {
    let mut seen = Vec::new();
    loop {
        let update = event(stream).await;
        assert_eq!(update["job_id"], job_id, "{update}");
        let status = update["status"].clone();
        seen.push(update);
        if status == last {
            return seen;
        }
    }
}

#[tokio::test]
async fn every_window_follows_a_job_without_its_text() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let collection = engine.store.collection("docs").unwrap().unwrap();
    let mut first = listen(&engine, None).await;
    let mut second = listen(&engine, None).await;
    resync(&mut first).await;
    resync(&mut second).await;
    let docs = vec![SourceDoc {
        uri: "salary-of-jane.md".into(),
        title: "salary-of-jane".into(),
        kind: DocKind::Markdown,
        language: None,
        text: "# Pay\n\nThe confidential figure is 91000.".into(),
    }];
    let (job, _) = engine
        .start_ingest(
            collection.clone(),
            engine.pipeline(None).unwrap(),
            Some("secret-idempotency-key"),
            |_| async move { Ok(docs.into()) },
        )
        .unwrap();
    let seen = statuses(&mut first, &job.id, "succeeded").await;
    assert_eq!(seen, statuses(&mut second, &job.id, "succeeded").await);
    assert_eq!(seen[0]["status"], "queued");
    assert_eq!(seen[1]["status"], "running");
    for update in &seen {
        let mut fields: Vec<&str> = update
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        fields.sort_unstable();
        assert_eq!(
            fields,
            [
                "collection_id",
                "job_id",
                "kind",
                "progress",
                "status",
                "type"
            ]
        );
        assert_eq!(update["collection_id"], collection.id.as_str());
    }
    let text = serde_json::to_string(&seen).unwrap();
    for secret in ["salary", "91000", "secret-idempotency-key"] {
        assert!(!text.contains(secret), "{secret} in {text}");
    }
}

#[tokio::test]
async fn a_job_that_dies_is_announced_as_interrupted() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let collection = engine.store.collection("docs").unwrap().unwrap();
    let mut window = listen(&engine, None).await;
    resync(&mut window).await;
    let (job, _) = engine
        .start_ingest(
            collection,
            engine.pipeline(None).unwrap(),
            None,
            |_| async { panic!("the source loader died") },
        )
        .unwrap();
    statuses(&mut window, &job.id, "interrupted").await;
}

#[tokio::test]
async fn a_job_taken_over_by_another_process_is_announced_as_it_is_stored() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let collection = engine.store.collection("docs").unwrap().unwrap();
    let mut window = listen(&engine, None).await;
    resync(&mut window).await;
    let (release, released) = tokio::sync::oneshot::channel::<()>();
    let (job, _) = engine
        .start_ingest(
            collection.clone(),
            engine.pipeline(None).unwrap(),
            Some("retry"),
            |_| async move {
                let _ = released.await;
                Err(lumen_core::Error::Invalid("too late".into()))
            },
        )
        .unwrap();
    statuses(&mut window, &job.id, "running").await;
    let other = lumen_store::Store::open(&dir.path().join("lumen.db")).unwrap();
    std::fs::remove_dir_all(dir.path().join("owners")).unwrap();
    other.expire_leases(i64::MAX).unwrap();
    let (_, retried) = other
        .create_job("ingest", Some(&collection.id), Some("retry"))
        .unwrap();
    assert!(retried);
    release.send(()).unwrap();
    assert_eq!(event(&mut window).await["status"], "queued");
}

#[tokio::test]
async fn events_stop_at_the_collections_a_key_may_read() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let open = engine.store.collection("docs").unwrap().unwrap().id;
    let restricted = engine
        .store
        .create_collection("hr", LlmPolicy::LocalOnly)
        .unwrap()
        .id;
    engine
        .store
        .set_read_groups(&restricted, &["hr".into()])
        .unwrap();
    let (_, eng) = key(&engine, "eng", &["eng"]);
    let (_, hr) = key(&engine, "hr", &["hr"]);
    let (_, admin) = key(&engine, "all", &["*"]);
    let mut eng = listen(&engine, Some(&eng)).await;
    let mut hr = listen(&engine, Some(&hr)).await;
    let mut admin = listen(&engine, Some(&admin)).await;
    for stream in [&mut eng, &mut hr, &mut admin] {
        resync(stream).await;
    }
    engine.events.publish(job_in(Some(&restricted), "private"));
    engine.events.publish(job_in(None, "nowhere"));
    engine.events.publish(job_in(Some(&open), "public"));
    assert_eq!(event(&mut eng).await["job_id"], "public");
    assert_eq!(event(&mut hr).await["job_id"], "private");
    assert_eq!(event(&mut hr).await["job_id"], "public");
    for expected in ["private", "nowhere", "public"] {
        assert_eq!(event(&mut admin).await["job_id"], expected);
    }
}

#[tokio::test]
async fn a_slow_listener_is_told_to_read_the_state_again() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let mut slow = listen(&engine, None).await;
    for n in 0..1000 {
        engine.events.publish(job_in(None, &n.to_string()));
    }
    resync(&mut slow).await;
    resync(&mut slow).await;
    engine.events.publish(job_in(None, "after"));
    assert_eq!(event(&mut slow).await["job_id"], "after");
}

#[tokio::test]
async fn a_new_connection_starts_from_the_present_not_the_past() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let mut window = listen(&engine, None).await;
    resync(&mut window).await;
    drop(window);
    engine.events.publish(job_in(None, "missed"));
    let mut window = listen(&engine, None).await;
    resync(&mut window).await;
    tokio::time::pause();
    assert_eq!(frame(&mut window).await.as_deref(), Some(":\n\n"));
    engine.events.publish(job_in(None, "next"));
    assert_eq!(event(&mut window).await["job_id"], "next");
}

#[tokio::test]
async fn a_quiet_stream_stays_open() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let mut window = listen(&engine, None).await;
    resync(&mut window).await;
    tokio::time::pause();
    for _ in 0..3 {
        assert_eq!(frame(&mut window).await.as_deref(), Some(":\n\n"));
    }
    engine.events.publish(job_in(None, "late"));
    assert_eq!(event(&mut window).await["job_id"], "late");
}

#[tokio::test]
async fn a_revoked_key_loses_its_open_stream() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let (id, secret) = key(&engine, "eng", &["eng"]);
    let mut window = listen(&engine, Some(&secret)).await;
    resync(&mut window).await;
    engine.store.revoke_api_key(&id).unwrap();
    engine.events.publish(job_in(None, "after"));
    assert_eq!(frame(&mut window).await, None);
}

#[tokio::test]
async fn a_stream_without_a_key_ends_when_keys_are_required() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let mut window = listen(&engine, None).await;
    resync(&mut window).await;
    key(&engine, "first", &["*"]);
    engine.events.publish(job_in(None, "after"));
    assert_eq!(frame(&mut window).await, None);
}

async fn listeners(engine: &Engine, expected: usize) {
    for _ in 0..200 {
        if engine.events.listeners() == expected {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    panic!("{} listeners, not {expected}", engine.events.listeners());
}

#[tokio::test]
async fn a_lost_client_is_dropped_and_a_stopping_server_ends_the_rest() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/v1/events", listener.local_addr().unwrap());
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let server = tokio::spawn(lumen_server::api::serve_until(
        engine.clone(),
        listener,
        async {
            let _ = stopped.await;
        },
    ));
    let mut lost = reqwest::get(&url).await.unwrap();
    let mut kept = reqwest::get(&url).await.unwrap();
    assert!(lost.chunk().await.unwrap().is_some());
    assert!(kept.chunk().await.unwrap().is_some());
    listeners(&engine, 2).await;
    drop(lost);
    listeners(&engine, 1).await;
    stop.send(()).unwrap();
    let limit = std::time::Duration::from_secs(10);
    let end = tokio::time::timeout(limit, kept.chunk()).await;
    assert!(
        end.expect("the stream outlived the stop")
            .unwrap()
            .is_none()
    );
    tokio::time::timeout(limit, server)
        .await
        .expect("the server did not stop")
        .unwrap()
        .unwrap();
}

#[tokio::test]
async fn an_open_stream_follows_a_change_to_the_keys_groups() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let open = engine.store.collection("docs").unwrap().unwrap().id;
    let restricted = engine
        .store
        .create_collection("hr", LlmPolicy::LocalOnly)
        .unwrap()
        .id;
    engine
        .store
        .set_read_groups(&restricted, &["hr".into()])
        .unwrap();
    let (id, secret) = key(&engine, "moved", &["hr"]);
    let mut window = listen(&engine, Some(&secret)).await;
    resync(&mut window).await;
    engine.events.publish(job_in(Some(&restricted), "before"));
    assert_eq!(event(&mut window).await["job_id"], "before");
    engine.store.set_key_groups(&id, &["eng".into()]).unwrap();
    engine.events.publish(job_in(Some(&restricted), "after"));
    engine.events.publish(job_in(Some(&open), "public"));
    assert_eq!(event(&mut window).await["job_id"], "public");
}

#[tokio::test]
async fn one_key_cannot_hold_streams_without_limit() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let (_, greedy) = key(&engine, "greedy", &["eng"]);
    let (_, other) = key(&engine, "other", &["eng"]);
    let app = lumen_server::api::router(engine.clone());
    let open = |secret: &str| {
        app.clone().oneshot(
            Request::get("/v1/events")
                .header("authorization", format!("Bearer {secret}"))
                .body(Body::empty())
                .unwrap(),
        )
    };
    let mut held = Vec::new();
    for _ in 0..32 {
        let response = open(&greedy).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        held.push(response);
    }
    let refused = open(&greedy).await.unwrap();
    assert_eq!(refused.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(open(&other).await.unwrap().status(), StatusCode::OK);
    held.pop();
    assert_eq!(open(&greedy).await.unwrap().status(), StatusCode::OK);
}

#[tokio::test]
async fn another_site_cannot_take_the_owners_streams() {
    let dir = tempfile::tempdir().unwrap();
    let app = lumen_server::api::router(engine(dir.path()).await);
    let open = |from: Option<&str>| {
        let mut request = Request::get("/v1/events").header("host", "127.0.0.1:7777");
        if let Some(site) = from {
            request = request.header("sec-fetch-site", site);
        }
        app.clone().oneshot(request.body(Body::empty()).unwrap())
    };
    let mut held = Vec::new();
    for site in ["cross-site", "same-site"].repeat(32) {
        let response = open(Some(site)).await.unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{site}");
        held.push(response);
    }
    for site in [None, Some("same-origin"), Some("none")] {
        assert_eq!(
            open(site).await.unwrap().status(),
            StatusCode::OK,
            "{site:?}"
        );
    }
}

#[tokio::test]
async fn the_start_secret_holder_keeps_its_stream_while_keys_exist() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine_started_with_secret(dir.path()).await;
    let mut earlier = listen(&engine, Some(START_SECRET)).await;
    resync(&mut earlier).await;
    key(&engine, "eng", &["eng"]);
    let mut later = listen(&engine, Some(START_SECRET)).await;
    resync(&mut later).await;

    engine.events.publish(job_in(None, "j"));
    for stream in [&mut earlier, &mut later] {
        assert_eq!(event(stream).await["job_id"], "j");
    }
}

#[tokio::test]
async fn background_work_can_be_paused_and_resumed() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let (status, body) = call_json(&engine, "GET", "/v1/background", None).await;
    assert_eq!((status, body), (StatusCode::OK, json!({ "paused": false })));
    for paused in [true, true, false, false] {
        let asked = json!({ "paused": paused });
        let (status, body) = call_json(&engine, "PUT", "/v1/background", Some(asked.clone())).await;
        assert_eq!((status, body), (StatusCode::OK, asked.clone()));
        assert_eq!(engine.background_paused(), paused);
        let (_, body) = call_json(&engine, "GET", "/v1/background", None).await;
        assert_eq!(body, asked);
    }
}

#[tokio::test]
async fn backup_and_background_routes_need_an_admin_of_every_group() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let admin = key_in(&engine, "admin", &["*"]);
    let refused = [
        key_as(&engine, "reader", &["*"], Some(lumen_store::Role::Reader)),
        key_as(&engine, "editor", &["*"], Some(lumen_store::Role::Editor)),
        key_as(&engine, "hr-admin", &["hr"], Some(lumen_store::Role::Admin)),
    ];
    let saved = dir.path().join("saved");
    let folder = json!({ "folder": saved.to_string_lossy() });
    for key in &refused {
        for (method, uri, body) in [
            ("GET", "/v1/background", None),
            ("PUT", "/v1/background", Some(json!({ "paused": true }))),
            ("GET", "/v1/backup", None),
            ("POST", "/v1/backup/export", Some(folder.clone())),
            ("POST", "/v1/backup/restore", Some(folder.clone())),
            ("DELETE", "/v1/backup/restore", None),
        ] {
            let (status, body) = call_as(&engine, key, method, uri, body).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{method} {uri} {body}");
        }
    }
    assert!(!saved.exists());
    assert!(!engine.background_paused());
    let (status, body) = call_as(&engine, &admin, "GET", "/v1/backup", None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["restore_pending"], false);
}

#[tokio::test]
async fn a_failed_restore_says_why_and_a_running_data_folder_is_no_source() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let data = engine.config.data_dir.clone();
    let saved = tempfile::tempdir().unwrap();

    let own = json!({ "folder": data.to_string_lossy() });
    let (status, body) = call_json(&engine, "POST", "/v1/backup/restore", Some(own)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(body.to_string().contains("running Lumen"), "{body}");

    let folder = json!({ "folder": saved.path().to_string_lossy() });
    let (_, exported) = call_json(&engine, "POST", "/v1/backup/export", Some(folder)).await;
    let export = json!({ "folder": exported["path"] });
    let (status, body) = call_json(&engine, "POST", "/v1/backup/restore", Some(export)).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    let (_, waiting) = call_json(&engine, "GET", "/v1/backup", None).await;
    assert_eq!(waiting["restore_error"], Value::Null);

    lumen_server::restore::apply(&data, lumen_core::now_ms()).unwrap();
    let (_, failed) = call_json(&engine, "GET", "/v1/backup", None).await;
    assert_eq!(failed["restore_pending"], true);
    let reason = failed["restore_error"].as_str().unwrap();
    assert!(reason.contains("another Lumen process"), "{reason}");

    call_json(&engine, "DELETE", "/v1/backup/restore", None).await;
    let (_, cancelled) = call_json(&engine, "GET", "/v1/backup", None).await;
    assert_eq!(cancelled["restore_error"], Value::Null);
}

#[tokio::test]
async fn the_help_page_holds_no_document_text_question_or_key() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let collection = engine.collection("docs").unwrap();
    let marked = SourceDoc {
        uri: "marked.md".into(),
        title: "MARKEDTITLE".into(),
        kind: DocKind::Markdown,
        language: None,
        text: "# Retention\n\nThe MARKEDDOCUMENT logs are retained for thirty days.".into(),
    };
    let pipeline = engine.pipeline(None).unwrap();
    engine
        .ingest(&collection, vec![marked].into(), &pipeline, |_, _| {})
        .await
        .unwrap();
    call(
        &engine,
        "POST",
        "/v1/query",
        Some(json!({"collection": "docs", "query": "MARKEDQUESTION how long are logs kept?"})),
    )
    .await;
    let secret = "lmn_MARKEDKEY_0123456789";
    engine
        .store
        .insert_api_key(
            "MARKEDNAME",
            "lmn_MARK",
            &hash_key(secret),
            &["*".to_string()],
            Some(lumen_store::Role::Admin),
        )
        .unwrap();
    for log in ["server.log", "desktop.log"] {
        std::fs::write(dir.path().join(log), "MARKEDLOGLINE").unwrap();
    }
    lumen_core::crash::write(dir.path(), "lumen", "panic at src/a.rs:1").unwrap();
    std::fs::write(
        dir.path().join(lumen_core::crash::FOLDER).join("notes.md"),
        "MARKEDNOTE",
    )
    .unwrap();

    let request = Request::get("/v1/help")
        .header("authorization", format!("Bearer {secret}"))
        .body(Body::empty())
        .unwrap();
    let response = lumen_server::api::router(engine.clone())
        .oneshot(request)
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .unwrap();
    let shown = String::from_utf8(bytes.to_vec()).unwrap();
    assert!(!shown.contains("MARK"), "{shown}");

    let help: Value = serde_json::from_str(&shown).unwrap();
    assert_eq!(help["version"], env!("CARGO_PKG_VERSION"));
    let preview = env!("CARGO_PKG_VERSION").contains('-');
    assert_eq!(help["channel"], if preview { "preview" } else { "stable" });
    assert_eq!(help["crashes"].as_array().map(Vec::len), Some(1));
    assert_eq!(
        help["crashes"][0]["text"]
            .as_str()
            .map(|t| t.ends_with("what: panic at src/a.rs:1\n")),
        Some(true)
    );
    let part = |name: &str| {
        help["parts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == name)
            .and_then(|p| p["bytes"].as_u64())
            .unwrap()
    };
    assert!(part("Documents and history") > 0);
    assert!(part("Search data") > 0);
    assert!(part("Logs and crash files") > 0);
    let checks: Vec<&str> = help["checks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        checks,
        [
            "profile", "data_dir", "verifier", "cascade", "memory", "proxy"
        ]
    );
}

#[tokio::test]
async fn the_help_page_is_only_for_the_owner() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let callers = [
        (None, StatusCode::UNAUTHORIZED),
        (
            Some(key_as(
                &engine,
                "group-admin",
                &["team"],
                Some(lumen_store::Role::Admin),
            )),
            StatusCode::FORBIDDEN,
        ),
        (
            Some(key_as(
                &engine,
                "editor",
                &["*"],
                Some(lumen_store::Role::Editor),
            )),
            StatusCode::FORBIDDEN,
        ),
    ];
    for (secret, expected) in callers {
        let mut request = Request::get("/v1/help");
        if let Some(secret) = secret {
            request = request.header("authorization", format!("Bearer {secret}"));
        }
        let response = lumen_server::api::router(engine.clone())
            .oneshot(request.body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), expected);
    }
}

#[tokio::test]
async fn checks_run_at_the_same_time_all_see_a_writable_data_folder() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let failed: usize = std::thread::scope(|scope| {
        let runs: Vec<_> = (0..8)
            .map(|_| {
                scope.spawn(|| {
                    (0..50)
                        .flat_map(|_| lumen_server::doctor::machine(Some(&engine.config)))
                        .filter(|check| {
                            check.name == "data_dir"
                                && check.status != lumen_server::doctor::Status::Ok
                        })
                        .count()
                })
            })
            .collect();
        runs.into_iter().map(|run| run.join().unwrap()).sum()
    });
    assert_eq!(failed, 0);
}

#[tokio::test]
async fn only_an_editor_teaches_a_project_through_feedback() {
    use lumen_store::{
        DEFAULT_PROJECT, LOCAL_WORKSPACE, MessageRole, MessageStatus, NewMessage, Part, Role,
    };
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let (captured, claims) = drafted_trace(None);
    let trace = captured.id.clone();
    let viewer = key_as(&engine, "viewer", &["*"], Some(Role::Reader));
    let editor = key_as(&engine, "editor", &["*"], Some(Role::Editor));
    let store = &engine.store;
    let conversation = store
        .create_conversation(LOCAL_WORKSPACE, DEFAULT_PROJECT, "Refunds", "erin")
        .unwrap();
    let said = NewMessage {
        imported: false,
        parent_id: None,
        role: MessageRole::Assistant,
        parts: vec![Part::text("Refunds take a month.")],
        answer_kind: None,
        connection_id: None,
        model: None,
        status: MessageStatus::Done,
    };
    let message = store
        .add_message(LOCAL_WORKSPACE, &conversation.id, &said, "erin")
        .unwrap();
    store
        .insert_answer_trace(&captured, &claims, &message.id)
        .unwrap();
    let body = json!({ "trace_id": trace, "claims": [{ "index": 0, "verdict": "confirm" }] });

    for (key, expected) in [(&viewer, 0), (&editor, 1)] {
        let (status, _) = call_as(
            &engine,
            key,
            "POST",
            "/v1/feedback/claims",
            Some(body.clone()),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
        let signals = engine
            .store
            .learning_signals(LOCAL_WORKSPACE, DEFAULT_PROJECT)
            .unwrap();
        assert_eq!(signals.len(), expected);
    }
}

#[tokio::test]
async fn erasing_says_what_is_kept_and_old_copies_go_only_when_asked() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let clone = dir.path().join("scratch/git-notes-1");
    std::fs::create_dir_all(&clone).unwrap();
    std::fs::write(clone.join("a.md"), "zanzibarquokka").unwrap();
    let previous = dir.path().join("before-restore-1");
    std::fs::create_dir_all(&previous).unwrap();
    engine.continue_reading().unwrap();
    assert!(!clone.exists());
    let collection = engine.store.collections().unwrap().remove(0);

    let uri = format!("/v1/collections/{}/erase-removed", collection.id);
    let (status, erased) = call_json(&engine, "POST", &uri, None).await;

    assert_eq!(status, StatusCode::OK, "{erased}");
    assert_eq!(erased["finished"], true);
    let kept = erased["kept"].to_string();
    assert!(kept.contains("Messages, tool results"), "{kept}");
    assert!(kept.contains("/v1/backup/old-copies"), "{kept}");
    assert!(previous.exists());
    let (status, deleted) = call_json(&engine, "DELETE", "/v1/backup/old-copies", None).await;
    assert_eq!(status, StatusCode::OK, "{deleted}");
    assert!(!previous.exists());
}

async fn nothing_left_to_erase(engine: &Engine) {
    for _ in 0..600 {
        let noted = engine.store.setting("unfinished_erasures").unwrap();
        if noted.is_none_or(|ids| ids == "[]") {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("the erasing was never finished");
}

#[tokio::test]
async fn a_scratch_copy_in_use_leaves_erasing_unfinished_until_the_next_start() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let clone = dir.path().join("scratch/git-notes-1");
    std::fs::create_dir_all(&clone).unwrap();
    let lock = std::fs::File::create(dir.path().join("scratch/git-notes-1.lock")).unwrap();
    lock.try_lock().unwrap();
    let collection = engine.store.collections().unwrap().remove(0);
    let uri = format!("/v1/collections/{}/erase-removed", collection.id);

    let (status, erased) = call_json(&engine, "POST", &uri, None).await;

    assert_eq!(status, StatusCode::OK, "{erased}");
    assert_eq!(erased["finished"], false);
    assert!(erased["kept"].to_string().contains("Not finished yet"));
    let noted = engine
        .store
        .setting("unfinished_erasures")
        .unwrap()
        .unwrap();
    assert!(noted.contains(&collection.id), "{noted}");
    drop(lock);
    engine.continue_reading().unwrap();
    nothing_left_to_erase(&engine).await;
    assert!(!clone.exists());
}

#[tokio::test]
async fn an_error_in_the_middle_of_erasing_is_taken_up_at_the_next_start() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let scratch = dir.path().join("scratch");
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::write(&scratch, "not a folder").unwrap();
    let collection = engine.store.collections().unwrap().remove(0);
    let uri = format!("/v1/collections/{}/erase-removed", collection.id);

    let (status, answer) = call_json(&engine, "POST", &uri, None).await;

    assert!(status.is_server_error(), "{status} {answer}");
    let noted = engine
        .store
        .setting("unfinished_erasures")
        .unwrap()
        .unwrap();
    assert!(noted.contains(&collection.id), "{noted}");
    std::fs::remove_file(&scratch).unwrap();
    engine.continue_reading().unwrap();
    nothing_left_to_erase(&engine).await;
}

#[tokio::test]
async fn a_key_for_one_group_cannot_delete_the_old_copies() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine_with(dir.path(), |c| c.require_auth = true).await;
    let previous = dir.path().join("before-restore-1");
    std::fs::create_dir_all(&previous).unwrap();
    let (_, secret) = key(&engine, "team", &["team"]);

    let (status, answer) = call_as(&engine, &secret, "DELETE", "/v1/backup/old-copies", None).await;

    assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
    assert!(previous.exists());
}

#[tokio::test]
async fn a_remembered_verdict_never_decides_whether_a_fact_is_verified() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path()).await;
    let (_, done) = asked(&engine, "What happens when the owner goes out of scope?").await;
    let claims = engine
        .store
        .claims_for_trace(done["trace_id"].as_str().unwrap())
        .unwrap();
    let target = claims
        .iter()
        .find(|c| c.verdict == "supported" && !c.evidence.is_empty())
        .expect("a supported claim with evidence");
    sql(
        dir.path(),
        "INSERT INTO claim_labels (claim_id, status, supported, posterior, pessimistic, votes,
         blind_votes, champion_supported, run_id, updated_at)
         VALUES (?1, 'trusted', 0, 0.0, 0.999, 1, 1, NULL, 'r', 1)",
        &[&target.id],
    );
    let scope = format!("collection:{}", target.collection_id.clone().unwrap());
    sql(
        dir.path(),
        "INSERT INTO memory_gates (scope, applies, wins, losses, e_value, switches, updated_at)
         VALUES (?1, 1, 8, 0, 1.0, 1, 1)",
        &[&scope],
    );
    let said = json!({ "statement": target.claim_text });
    let (status, fact) = call_json(&engine, "POST", "/v1/facts", Some(said)).await;
    assert_eq!(status, StatusCode::CREATED, "{fact}");
    let at = &target.evidence[0];
    let place = json!({
        "document_id": at.source_id,
        "revision": at.revision.as_ref().unwrap().parse::<u32>().unwrap(),
        "start": at.start,
        "end": at.end,
    });
    let uri = format!("/v1/facts/{}/verify", fact["id"].as_str().unwrap());

    let (status, verified) = call_json(&engine, "POST", &uri, Some(place)).await;

    assert_eq!(status, StatusCode::OK, "{verified}");
    assert_eq!(verified["level"], 3);
}
