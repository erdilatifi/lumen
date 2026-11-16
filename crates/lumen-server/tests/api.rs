use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use lumen_core::config::PipelineConfig;
use lumen_core::types::{DocKind, LlmPolicy, SourceDoc};
use lumen_llm::ProviderConfig;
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

async fn mock_llm() -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = lumen_server::mock::router(lumen_server::mock::MockOptions {
        fail_every: None,
        delay_ms: 0,
    });
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    format!("http://{addr}/v1")
}

async fn engine(dir: &std::path::Path) -> Arc<Engine> {
    engine_with(dir, |_| {}).await
}

async fn engine_with(dir: &std::path::Path, tweak: impl FnOnce(&mut ServerConfig)) -> Arc<Engine> {
    let mut pipeline = PipelineConfig {
        embedder: "hash-256".into(),
        ..PipelineConfig::default()
    };
    pipeline.verify.model = "lexical".into();
    pipeline.rerank.model = "lexical".into();
    let provider = ProviderConfig {
        name: "mock".into(),
        base_url: mock_llm().await,
        model: "lumen-mock".into(),
        api_key_env: None,
        local: Some(true),
        max_concurrency: 4,
        timeout_secs: 10,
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
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    let (status, trace) = call_json(&engine, "GET", &format!("/v1/traces/{trace_id}"), None).await;
    assert_eq!(status, StatusCode::OK, "{trace}");
    assert!(!trace["claims"].as_array().unwrap().is_empty());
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
    assert_eq!(list["result"]["tools"].as_array().unwrap().len(), 6);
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
    let (status, created) =
        call_json(&engine, "POST", "/v1/keys", Some(json!({ "name": "test" }))).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let key = created["key"].as_str().unwrap().to_string();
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
async fn unreachable_provider_falls_back_to_a_checked_extractive_answer() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine_with(dir.path(), |c| {
        c.providers[0].base_url = "http://127.0.0.1:9/v1".into();
        c.providers[0].timeout_secs = 2;
    })
    .await;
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
