use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use lumen_core::config::PipelineConfig;
use lumen_core::types::{DocKind, SourceDoc};
use lumen_server::{Engine, ServerConfig};
use lumen_store::{
    DEFAULT_PROJECT, LOCAL_WORKSPACE, NewMessage, NewOutput, NewVersion, Part, Role,
};
use serde_json::{Value, json};
use tower::ServiceExt;

fn engine(dir: &Path) -> Arc<Engine> {
    let mut pipeline = PipelineConfig {
        embedder: "hash-256".into(),
        ..PipelineConfig::default()
    };
    pipeline.verify.model = "lexical".into();
    pipeline.rerank.model = "lexical".into();
    Engine::new(ServerConfig {
        data_dir: dir.to_path_buf(),
        configs_dir: Path::new(env!("CARGO_MANIFEST_DIR")).join("../../configs"),
        models_dir: dir.join("models"),
        web_dir: None,
        pipeline,
        providers: Vec::new(),
        vector_backend: "flat".into(),
        qdrant_url: None,
        require_auth: false,
        rate_per_minute: 60_000,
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
    .unwrap()
}

fn key(engine: &Engine, name: &str, groups: &[&str], role: Role) -> String {
    let key = lumen_server::api::guard::generate_key();
    let hash = lumen_server::api::guard::hash_key(&key);
    let groups: Vec<String> = groups.iter().map(|g| g.to_string()).collect();
    engine
        .store
        .insert_api_key(name, &key[..12], &hash, &groups, Some(role))
        .unwrap();
    key
}

async fn call(
    engine: &Arc<Engine>,
    key: Option<&str>,
    method: &str,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json");
    if let Some(key) = key {
        request = request.header("authorization", format!("Bearer {key}"));
    }
    let body = body.map_or_else(Body::empty, |b| Body::from(b.to_string()));
    let response = lumen_server::api::router(engine.clone())
        .oneshot(request.body(body).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 64 << 20)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn made(engine: &Arc<Engine>, key: Option<&str>, uri: &str, body: Value) -> Value {
    let (status, made) = call(engine, key, "POST", uri, Some(body)).await;
    assert_eq!(status, StatusCode::CREATED, "{made}");
    made
}

async fn add_files(engine: &Arc<Engine>, collection: &str, files: &[(&str, &str)]) {
    let docs: Vec<SourceDoc> = files
        .iter()
        .map(|(uri, text)| SourceDoc {
            uri: (*uri).into(),
            title: (*uri).into(),
            kind: DocKind::Markdown,
            language: None,
            text: (*text).into(),
        })
        .collect();
    let collection = engine.store.collection(collection).unwrap().unwrap();
    let pipeline = engine.pipeline(None).unwrap();
    engine
        .ingest(&collection, docs.into(), &pipeline, |_, _| {})
        .await
        .unwrap();
}

fn talk(engine: &Engine, project: &str, by: &str, title: &str, text: &str) -> String {
    let store = &engine.store;
    let talk = store
        .create_conversation(LOCAL_WORKSPACE, project, title, by)
        .unwrap();
    let message = NewMessage {
        parts: vec![Part::text(text)],
        ..NewMessage::default()
    };
    store
        .add_message(LOCAL_WORKSPACE, &talk.id, &message, by)
        .unwrap();
    talk.id
}

fn result(engine: &Engine, project: &str, by: &str, title: &str, content: &str) -> String {
    let new = NewOutput {
        project_id: project.into(),
        title: title.into(),
        first: NewVersion {
            content: content.into(),
            ..NewVersion::default()
        },
        ..NewOutput::default()
    };
    engine
        .store
        .create_output(LOCAL_WORKSPACE, &new, by)
        .unwrap()
        .id
}

fn names(found: &Value, kind: &str, field: &str) -> Vec<String> {
    found[kind]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f[field].as_str().unwrap().to_owned())
        .collect()
}

async fn search(engine: &Arc<Engine>, key: Option<&str>, query: &str) -> Value {
    let (status, found) = call(engine, key, "GET", &format!("/v1/search?{query}"), None).await;
    assert_eq!(status, StatusCode::OK, "{found}");
    found
}

fn kinds(found: &Value) -> [usize; 3] {
    ["files", "conversations", "results"].map(|kind| found[kind].as_array().unwrap().len())
}

const BEDS: &str = "# Beds\n\nBeans grow best in warm soil. <script>alert(1)</script> Water them.";
const SHED: &str = "# Shed\n\nThe shed needs a new roof before winter.";

struct Rig {
    engine: Arc<Engine>,
    project: String,
    collection: String,
    _dir: tempfile::TempDir,
}

async fn rig() -> Rig {
    let dir = tempfile::tempdir().unwrap();
    let e = engine(dir.path());
    let project = made(&e, None, "/v1/projects", json!({"name": "Garden"})).await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let uri = format!("/v1/projects/{project}/collections");
    let linked = made(&e, None, &uri, json!({"display_name": "Files"})).await;
    let collection = linked["collection"]["id"].as_str().unwrap().to_owned();
    add_files(&e, &collection, &[("beds.md", BEDS), ("shed.md", SHED)]).await;
    talk(&e, &project, "owner", "Spring", "When do I plant beans?");
    result(
        &e,
        &project,
        "owner",
        "Shopping",
        "Buy beans and <b>twine</b>.",
    );
    Rig {
        engine: e,
        project,
        collection,
        _dir: dir,
    }
}

#[tokio::test]
async fn files_conversations_and_results_are_found_as_plain_text() {
    let r = rig().await;
    let found = search(&r.engine, None, "q=beans").await;
    assert_eq!(names(&found, "files", "name")[0], "beds.md");
    assert_eq!(found["files"][0]["collection_name"], "Files");
    assert_eq!(found["files"][0]["by_word"], true);
    let text = found["files"][0]["text"].as_str().unwrap();
    assert!(text.contains("Beans grow best") && text.contains("<script>alert(1)</script>"));
    assert_eq!(names(&found, "conversations", "title"), ["Spring"]);
    assert_eq!(found["conversations"][0]["project_name"], "Garden");
    assert_eq!(
        names(&found, "results", "text"),
        ["Buy beans and <b>twine</b>."]
    );
    assert_eq!(
        (&found["words_only"], &found["not_searched"]),
        (&json!([]), &json!([]))
    );
    let one = search(&r.engine, None, "q=beans&limit=1").await;
    assert_eq!(kinds(&one), [1, 1, 1]);
}

#[tokio::test]
async fn a_file_is_found_without_a_word_of_the_question_in_it() {
    let r = rig().await;
    let found = search(&r.engine, None, "q=beanz+sunshine").await;
    let files = found["files"].as_array().unwrap();
    assert!(
        !files.is_empty() && files.iter().all(|f| f["by_word"] == false),
        "{found}"
    );
    assert_eq!(kinds(&found)[1..], [0, 0]);
}

#[tokio::test]
async fn a_search_stays_in_the_project_it_names() {
    let r = rig().await;
    talk(
        &r.engine,
        DEFAULT_PROJECT,
        "owner",
        "Soup",
        "Beans with salt.",
    );
    let here = search(
        &r.engine,
        None,
        &format!("q=beans&project_id={}", r.project),
    )
    .await;
    assert_eq!(names(&here, "conversations", "title"), ["Spring"]);
    assert_eq!(kinds(&here)[2], 1);
    let other = search(
        &r.engine,
        None,
        &format!("q=beans&project_id={DEFAULT_PROJECT}"),
    )
    .await;
    assert_eq!(names(&other, "conversations", "title"), ["Soup"]);
    assert_eq!((kinds(&other)[0], kinds(&other)[2]), (0, 0));
    assert_eq!(kinds(&search(&r.engine, None, "q=beans").await)[1], 2);
}

#[tokio::test]
async fn what_was_archived_deleted_or_removed_is_not_found() {
    let r = rig().await;
    let project = format!("/v1/projects/{}", r.project);
    let archive = |status: &str| Some(json!({ "status": status }));
    let set = call(&r.engine, None, "PATCH", &project, archive("archived")).await;
    assert_eq!(set.0, StatusCode::OK);
    assert_eq!(kinds(&search(&r.engine, None, "q=beans").await), [0, 0, 0]);
    let uri = format!("/v1/search?q=beans&project_id={}", r.project);
    let (status, refused) = call(&r.engine, None, "GET", &uri, None).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(refused["detail"].as_str().unwrap().contains("archived"));
    call(&r.engine, None, "PATCH", &project, archive("active")).await;
    assert_eq!(
        kinds(&search(&r.engine, None, "q=beans").await)[1..],
        [1, 1]
    );

    let link = format!("{project}/collections/{}", r.collection);
    let removed = call(&r.engine, None, "DELETE", &link, None).await;
    assert_eq!(removed.0, StatusCode::NO_CONTENT);
    assert_eq!(kinds(&search(&r.engine, None, "q=beans").await), [0, 1, 1]);
    call(&r.engine, None, "DELETE", &project, None).await;
    assert_eq!(kinds(&search(&r.engine, None, "q=beans").await), [0, 0, 0]);
    assert_eq!(
        call(&r.engine, None, "GET", &uri, None).await.0,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn a_key_finds_only_what_it_may_read() {
    let r = rig().await;
    let hr = key(&r.engine, "hr", &["hr"], Role::Editor);
    let other = key(&r.engine, "other", &["it"], Role::Reader);
    let mine = made(
        &r.engine,
        Some(&hr),
        "/v1/projects",
        json!({"name": "Mine"}),
    )
    .await;
    let mine = mine["id"].as_str().unwrap();
    let uri = format!("/v1/projects/{mine}/collections");
    let linked = made(
        &r.engine,
        Some(&hr),
        &uri,
        json!({"display_name": "Secret"}),
    )
    .await;
    let secret = linked["collection"]["id"].as_str().unwrap();
    add_files(
        &r.engine,
        secret,
        &[("pay.md", "# Pay\n\nBeans are paid in gold.")],
    )
    .await;
    let by = r
        .engine
        .store
        .project(LOCAL_WORKSPACE, mine)
        .unwrap()
        .unwrap();
    talk(&r.engine, mine, &by.created_by, "Pay talk", "Beans again");

    let found = search(&r.engine, Some(&hr), "q=beans").await;
    assert!(names(&found, "files", "name").contains(&"pay.md".to_owned()));
    assert_eq!(names(&found, "conversations", "title"), ["Pay talk"]);
    assert_eq!(kinds(&found)[2], 0);
    let found = search(&r.engine, Some(&other), "q=beans").await;
    assert!(!names(&found, "files", "name").contains(&"pay.md".to_owned()));
    assert_eq!(kinds(&found)[1..], [0, 0]);
    let theirs = format!("/v1/search?q=beans&project_id={mine}");
    assert_eq!(
        call(&r.engine, Some(&other), "GET", &theirs, None).await.0,
        StatusCode::NOT_FOUND
    );
    let all = key(&r.engine, "all", &["*"], Role::Reader);
    assert_eq!(kinds(&search(&r.engine, Some(&all), "q=beans").await)[1], 2);
}

#[tokio::test]
async fn conversations_and_results_are_searched_one_request_at_a_time() {
    let r = rig().await;
    let turn = r.engine.text_search.clone().acquire_owned().await.unwrap();
    let mut waiting = Box::pin(search(&r.engine, None, "q=beans"));
    let early = tokio::time::timeout(Duration::from_secs(2), &mut waiting).await;
    assert!(early.is_err());
    drop(turn);
    assert_eq!(kinds(&waiting.await)[1..], [1, 1]);
}

#[tokio::test]
async fn a_search_that_makes_no_sense_is_refused() {
    let r = rig().await;
    let long = format!("q={}", "a".repeat(2001));
    for query in ["", "q=", "q=%20", "q=a&limit=many", &long] {
        let (status, _) = call(&r.engine, None, "GET", &format!("/v1/search?{query}"), None).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{query}");
    }
    for query in ["q=%22", "q=beans%20OR%20", "q=*", "q=a&limit=0"] {
        search(&r.engine, None, query).await;
    }
}

#[tokio::test]
async fn a_collection_that_cannot_be_searched_is_named_and_the_rest_is_found() {
    let r = rig().await;
    let db = rusqlite::Connection::open(r.engine.config.db_path()).unwrap();
    let broken = "UPDATE collections SET default_index_id = 'gone' WHERE id = ?1";
    db.execute(broken, [&r.collection]).unwrap();
    let found = search(&r.engine, None, "q=beans").await;
    assert_eq!(found["not_searched"], json!(["Files"]));
    assert_eq!(kinds(&found), [0, 1, 1]);
}

#[tokio::test]
async fn a_search_leaves_no_trace_of_the_question() {
    let r = rig().await;
    search(&r.engine, None, "q=beans").await;
    let (_, traces) = call(&r.engine, None, "GET", "/v1/traces", None).await;
    assert_eq!(traces, json!([]));
}

#[tokio::test]
async fn files_are_searched_by_word_when_the_search_by_meaning_does_not_load() {
    let r = rig().await;
    let db = rusqlite::Connection::open(r.engine.config.db_path()).unwrap();
    db.execute("UPDATE indexes SET embedder = 'gone'", [])
        .unwrap();
    let engine = Engine::new(r.engine.config.clone()).unwrap();
    let found = search(&engine, None, "q=beans").await;
    assert_eq!(names(&found, "files", "name"), ["beds.md"]);
    assert_eq!(found["words_only"], json!(["Files"]));
    assert_eq!(found["not_searched"], json!([]));
}
