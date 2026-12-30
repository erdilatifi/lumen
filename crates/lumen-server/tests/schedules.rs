use std::path::Path;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use lumen_core::config::PipelineConfig;
use lumen_llm::{ProviderConfig, ProviderKind};
use lumen_server::config::ConsolidationConfig;
use lumen_server::{Engine, ServerConfig};
use lumen_store::{DEFAULT_PROJECT, LOCAL_WORKSPACE, NewSchedule, Repeats, Role, Schedule};
use serde_json::{Value, json};
use tower::ServiceExt;

fn provider(name: &str, local: bool) -> ProviderConfig {
    ProviderConfig {
        name: name.into(),
        base_url: "http://127.0.0.1:9".into(),
        model: "m".into(),
        api_key_env: None,
        local: Some(local),
        max_concurrency: 1,
        timeout_secs: 1,
        kind: ProviderKind::default(),
        api_version: None,
        named_only: false,
        openai_effort: Default::default(),
        openai_address: None,
    }
}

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
        providers: vec![provider("local", true), provider("hosted", false)],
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
        capture_verify: false,
        retention_days: 90,
        review: Default::default(),
        consolidation: ConsolidationConfig {
            nightly: false,
            min_free_mb: 0,
            ..Default::default()
        },
    })
    .unwrap()
}

fn key_for(engine: &Engine, group: &str, role: Role) -> String {
    let key = lumen_server::api::guard::generate_key();
    let hash = lumen_server::api::guard::hash_key(&key);
    let groups = [group.to_string()];
    engine
        .store
        .insert_api_key(group, &key[..12], &hash, &groups, Some(role))
        .unwrap();
    key
}

fn key(engine: &Engine) -> String {
    key_for(engine, "*", Role::Editor)
}

fn saved(engine: &Engine) -> Schedule {
    let task = NewSchedule {
        instruction: "Sum up the week".into(),
        provider: "local".into(),
        repeats: Repeats::Daily,
        time_zone: "UTC".into(),
        starts_at: 0,
        max_minutes: 5,
        max_steps: 10,
    };
    let added = engine
        .store
        .add_schedule(LOCAL_WORKSPACE, DEFAULT_PROJECT, &task, "owner")
        .unwrap();
    engine
        .store
        .enable_schedule(LOCAL_WORKSPACE, &added.id, i64::MAX)
        .unwrap()
}

async fn call(
    engine: &Arc<Engine>,
    key: &str,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, String) {
    send(engine, "POST", key, uri, body).await
}

async fn send(
    engine: &Arc<Engine>,
    method: &str,
    key: &str,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, String) {
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json");
    if !key.is_empty() {
        request = request.header("authorization", format!("Bearer {key}"));
    }
    let body = body.map_or_else(Body::empty, |b| Body::from(b.to_string()));
    let response = lumen_server::api::router(engine.clone())
        .oneshot(request.body(body).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .unwrap();
    (status, String::from_utf8_lossy(&bytes).into_owned())
}

fn asked_for(provider: &str) -> Value {
    json!({
        "instruction": "Sum up the week",
        "provider": provider,
        "repeats": "weekly",
        "time_zone": "Europe/Belgrade",
        "starts_at": 0,
        "max_minutes": 5,
        "max_steps": 10,
    })
}

fn collection() -> String {
    format!("/v1/projects/{DEFAULT_PROJECT}/schedules")
}

#[tokio::test]
async fn a_caller_without_proof_cannot_save_a_task() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path());

    let (status, told) = call(&engine, "", &collection(), Some(asked_for("local"))).await;

    assert_eq!(status, StatusCode::FORBIDDEN, "{told}");
    assert!(
        engine
            .store
            .schedules(LOCAL_WORKSPACE, DEFAULT_PROJECT)
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn a_hosted_model_is_refused_when_a_task_is_saved() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path());
    let key = key(&engine);

    let (status, told) = call(&engine, &key, &collection(), Some(asked_for("hosted"))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{told}");
    assert!(told.contains("on this computer"), "{told}");

    let (status, told) = call(&engine, &key, &collection(), Some(asked_for("local"))).await;
    assert_eq!(status, StatusCode::CREATED, "{told}");
}

#[tokio::test]
async fn a_hosted_model_is_refused_when_a_task_is_switched_on() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path());
    let key = key(&engine);
    let task = NewSchedule {
        instruction: "Sum up the week".into(),
        provider: "hosted".into(),
        repeats: Repeats::Daily,
        time_zone: "UTC".into(),
        starts_at: 0,
        max_minutes: 5,
        max_steps: 10,
    };
    let added = engine
        .store
        .add_schedule(LOCAL_WORKSPACE, DEFAULT_PROJECT, &task, "owner")
        .unwrap();

    let uri = format!("/v1/schedules/{}/enable", added.id);
    let (status, told) = call(&engine, &key, &uri, None).await;

    assert_eq!(status, StatusCode::BAD_REQUEST, "{told}");
    let after = engine.store.schedule(LOCAL_WORKSPACE, &added.id).unwrap();
    assert!(!after.enabled);
}

fn changes(id: &str) -> [(&'static str, String, Option<Value>); 4] {
    [
        ("POST", collection(), Some(asked_for("local"))),
        ("POST", format!("/v1/schedules/{id}/enable"), None),
        ("POST", format!("/v1/schedules/{id}/disable"), None),
        ("DELETE", format!("/v1/schedules/{id}"), None),
    ]
}

async fn refused_everywhere(engine: &Arc<Engine>, key: &str, expected: StatusCode) {
    let task = saved(engine);
    for (method, uri, body) in changes(&task.id) {
        let (status, told) = send(engine, method, key, &uri, body).await;
        assert_eq!(status, expected, "{method} {uri}: {told}");
    }
    let schedules = engine
        .store
        .schedules(LOCAL_WORKSPACE, DEFAULT_PROJECT)
        .unwrap();
    assert_eq!(schedules, vec![task]);
}

#[tokio::test]
async fn a_reader_changes_no_task() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path());
    let reader = key_for(&engine, "*", Role::Reader);
    refused_everywhere(&engine, &reader, StatusCode::FORBIDDEN).await;
}

#[tokio::test]
async fn a_key_of_someone_else_finds_no_task() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path());
    let other = key_for(&engine, "other", Role::Editor);
    refused_everywhere(&engine, &other, StatusCode::NOT_FOUND).await;
}

#[tokio::test]
async fn a_caller_without_proof_switches_off_and_deletes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path());
    let task = saved(&engine);
    for (method, uri) in [
        ("POST", format!("/v1/schedules/{}/enable", task.id)),
        ("POST", format!("/v1/schedules/{}/disable", task.id)),
        ("DELETE", format!("/v1/schedules/{}", task.id)),
    ] {
        let (status, told) = send(&engine, method, "", &uri, None).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {uri}: {told}");
    }
    let after = engine.store.schedule(LOCAL_WORKSPACE, &task.id).unwrap();
    assert_eq!(after, task);
}
