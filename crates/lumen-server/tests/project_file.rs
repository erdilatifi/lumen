use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use lumen_core::config::PipelineConfig;
use lumen_core::temporal::Validity;
use lumen_core::types::{DocKind, SourceDoc};
use lumen_ingest::Loaded;
use lumen_server::{Engine, ServerConfig};
use lumen_store::{LOCAL_WORKSPACE, Role};
use serde_json::{Value, json};
use tower::ServiceExt;

const TIDE: &str = "# Tides\n\nHigh water at the pier is at noon.";
const UNTIL: i64 = 4_000_000_000_000;

fn data_dir() -> tempfile::TempDir {
    tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap()
}

fn engine(dir: &Path, require_auth: bool) -> Arc<Engine> {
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
        require_auth,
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

async fn ok(e: &Arc<Engine>, method: &str, uri: &str, body: Value) -> Value {
    let body = (!body.is_null()).then_some(body);
    let (status, answer) = call(e, None, method, uri, body).await;
    assert!(status.is_success(), "{method} {uri}: {status} {answer}");
    answer
}

async fn finished(e: &Arc<Engine>, job: &str) {
    for _ in 0..600 {
        let found = e.store.job(job).unwrap().unwrap();
        match found.status.as_str() {
            "succeeded" => return,
            "failed" | "interrupted" => panic!("{:?}", found.message),
            _ => tokio::time::sleep(Duration::from_millis(50)).await,
        }
    }
    panic!("job {job} did not end");
}

async fn project_with_a_document(e: &Arc<Engine>) -> String {
    let project = ok(e, "POST", "/v1/projects", json!({ "name": "Harbour" })).await;
    let project = project["id"].as_str().unwrap().to_owned();
    let linked = ok(
        e,
        "POST",
        &format!("/v1/projects/{project}/collections"),
        json!({ "display_name": "Notes" }),
    )
    .await;
    let collection = linked["collection"]["id"].as_str().unwrap();
    let collection = e.store.collection(collection).unwrap().unwrap();
    let document = SourceDoc {
        uri: "tides.md".into(),
        title: "Tides".into(),
        kind: DocKind::Markdown,
        language: None,
        text: TIDE.into(),
    };
    let loaded = Loaded {
        validity: Validity {
            valid_until: Some(UNTIL),
            ..Validity::default()
        },
        ..vec![document].into()
    };
    let pipeline = e.pipeline(None).unwrap();
    e.ingest(&collection, loaded, &pipeline, |_, _| {})
        .await
        .unwrap();
    project
}

#[tokio::test]
async fn an_exported_project_is_searchable_after_import_elsewhere() {
    let (here, there) = (data_dir(), data_dir());
    let (source, target) = (engine(here.path(), false), engine(there.path(), false));
    let project = project_with_a_document(&source).await;
    let kept = ok(
        &source,
        "POST",
        "/v1/conversations",
        json!({ "project_id": project, "title": "Kept talk" }),
    )
    .await;
    let dropped = ok(
        &source,
        "POST",
        "/v1/conversations",
        json!({ "project_id": project, "title": "Smugglers cove" }),
    )
    .await;
    let dropped = dropped["id"].as_str().unwrap();
    ok(
        &source,
        "DELETE",
        &format!("/v1/conversations/{dropped}"),
        Value::Null,
    )
    .await;

    let file = ok(
        &source,
        "GET",
        &format!("/v1/projects/{project}/export"),
        Value::Null,
    )
    .await;
    assert!(!file.to_string().contains("Smugglers"), "{file}");
    assert!(!file["left_out"].as_array().unwrap().is_empty());
    assert!(kept["id"].is_string());

    let imported = ok(&target, "POST", "/v1/projects/import", file).await;
    for job in imported["jobs"].as_array().unwrap() {
        finished(&target, job.as_str().unwrap()).await;
    }
    let project = imported["project_id"].as_str().unwrap();
    let links = target
        .store
        .project_collections(LOCAL_WORKSPACE, project)
        .unwrap();
    let collection = &links[0].collection;
    let documents = target.store.documents(&collection.id).unwrap();
    assert_eq!(documents.len(), 1);
    assert_eq!(documents[0].validity.valid_until, Some(UNTIL));
    let found = ok(
        &target,
        "POST",
        "/v1/retrieve",
        json!({ "collection": collection.id, "query": "high water at the pier" }),
    )
    .await;
    assert!(found.to_string().contains("tides.md"), "{found}");
}

#[tokio::test]
async fn only_someone_who_sees_everything_moves_a_project() {
    let dir = data_dir();
    let e = engine(dir.path(), true);
    let everything = key(&e, "all", &["*"], Role::Admin);
    let team = key(&e, "team", &["team"], Role::Admin);
    let editor = key(&e, "editor", &["*"], Role::Editor);
    let (status, project) = call(
        &e,
        Some(&everything),
        "POST",
        "/v1/projects",
        Some(json!({ "name": "Harbour" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{project}");
    let export = format!("/v1/projects/{}/export", project["id"].as_str().unwrap());
    let (status, file) = call(&e, Some(&everything), "GET", &export, None).await;
    assert_eq!(status, StatusCode::OK, "{file}");
    let before = e.store.projects(LOCAL_WORKSPACE).unwrap().len();
    for lesser in [&team, &editor] {
        let (status, _) = call(&e, Some(lesser), "GET", &export, None).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (status, _) = call(
            &e,
            Some(lesser),
            "POST",
            "/v1/projects/import",
            Some(file.clone()),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }
    assert_eq!(e.store.projects(LOCAL_WORKSPACE).unwrap().len(), before);
}

#[tokio::test]
async fn a_file_larger_than_other_bodies_is_taken_and_a_damaged_one_is_not() {
    let dir = data_dir();
    let e = engine(dir.path(), false);
    let file = json!({
        "format": 1, "left_out": [], "name": "Big", "goal": "", "instructions": "",
        "status": "active", "collections": [], "outputs": [],
        "conversations": [{ "title": "Long", "status": "active", "messages": [{
            "parent": null, "role": "user", "answer_kind": null, "model": null,
            "status": "done",
            "parts": [{ "type": "text", "text": "x".repeat(lumen_server::api::BODY_LIMIT_BYTES) }],
        }]}],
    });
    let (status, answer) = call(&e, None, "POST", "/v1/projects/import", Some(file.clone())).await;
    assert_eq!(status, StatusCode::CREATED, "{}", answer["detail"]);
    let before = e.store.projects(LOCAL_WORKSPACE).unwrap().len();
    let mut damaged = file;
    damaged["format"] = json!(999);
    let (status, _) = call(&e, None, "POST", "/v1/projects/import", Some(damaged)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(e.store.projects(LOCAL_WORKSPACE).unwrap().len(), before);
}

#[tokio::test]
async fn an_import_that_stopped_before_indexing_is_indexed_at_the_next_start() {
    let (here, there) = (data_dir(), data_dir());
    let (source, target) = (engine(here.path(), false), engine(there.path(), false));
    let project = project_with_a_document(&source).await;
    let file = source
        .store
        .export_project(LOCAL_WORKSPACE, &project)
        .unwrap();
    let imported = target
        .store
        .import_project(LOCAL_WORKSPACE, &file, "owner")
        .unwrap();
    let collection = imported.collections[0].clone();

    target.continue_reading().unwrap();
    for _ in 0..600 {
        if target.store.unindexed_imports().unwrap().is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    assert!(target.store.unindexed_imports().unwrap().is_empty());
    let found = ok(
        &target,
        "POST",
        "/v1/retrieve",
        json!({ "collection": collection, "query": "high water at the pier" }),
    )
    .await;
    assert!(found.to_string().contains("tides.md"), "{found}");
    assert_eq!(
        target.store.documents(&collection).unwrap()[0]
            .validity
            .valid_until,
        Some(UNTIL)
    );
}

#[tokio::test]
async fn an_import_whose_indexing_cannot_start_still_answers_with_the_project() {
    let (here, there) = (data_dir(), data_dir());
    let (source, target) = (engine(here.path(), false), engine(there.path(), false));
    let project = project_with_a_document(&source).await;
    let export = format!("/v1/projects/{project}/export");
    let file = ok(&source, "GET", &export, Value::Null).await;
    rusqlite::Connection::open(there.path().join("lumen.db"))
        .unwrap()
        .execute_batch(
            "CREATE TRIGGER no_jobs BEFORE INSERT ON jobs
             BEGIN SELECT RAISE(FAIL, 'disk full'); END",
        )
        .unwrap();
    let before = target.store.projects(LOCAL_WORKSPACE).unwrap().len();

    let imported = ok(&target, "POST", "/v1/projects/import", file).await;

    assert!(imported["jobs"].as_array().unwrap().is_empty());
    assert_eq!(
        target.store.projects(LOCAL_WORKSPACE).unwrap().len(),
        before + 1
    );
    assert_eq!(target.store.unindexed_imports().unwrap().len(), 1);
}

#[tokio::test]
async fn imported_instructions_are_accepted_only_by_a_caller_who_shows_who_it_is() {
    let dir = data_dir();
    let e = engine(dir.path(), false);
    let project = ok(
        &e,
        "POST",
        "/v1/projects",
        json!({ "name": "Harbour", "instructions": "Answer in rhyme." }),
    )
    .await;
    let export = format!("/v1/projects/{}/export", project["id"].as_str().unwrap());
    let file = ok(&e, "GET", &export, Value::Null).await;
    let imported = ok(&e, "POST", "/v1/projects/import", file).await;
    let copy = format!("/v1/projects/{}", imported["project_id"].as_str().unwrap());
    let accept = json!({ "accept_imported": true });

    let (status, told) = call(&e, None, "PATCH", &copy, Some(accept.clone())).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{told}");
    assert!(told.to_string().contains("show who it is"), "{told}");
    let held = ok(&e, "GET", &copy, Value::Null).await;
    assert_eq!(held["instructions_held"], true, "{held}");

    let owner = key(&e, "owner", &["*"], Role::Admin);
    let (status, accepted) = call(&e, Some(&owner), "PATCH", &copy, Some(accept)).await;
    assert_eq!(status, StatusCode::OK, "{accepted}");
    let (_, released) = call(&e, Some(&owner), "GET", &copy, None).await;
    assert_eq!(released["instructions_held"], false, "{released}");
}
