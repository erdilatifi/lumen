use std::path::Path;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use lumen_core::config::PipelineConfig;
use lumen_server::{Engine, ServerConfig};
use lumen_store::{LOCAL_WORKSPACE, NewProject, ProjectChange, ProjectStatus, Role};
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
    key: &str,
    method: &str,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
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
    let bytes = axum::body::to_bytes(response.into_body(), 64 << 20)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

struct Setup {
    engine: Arc<Engine>,
    data: tempfile::TempDir,
    work: tempfile::TempDir,
    project: String,
    admin: String,
}

fn setup() -> Setup {
    let mut s = open_server();
    s.admin = key(&s.engine, "admin", &["*"], Role::Admin);
    s
}

fn open_server() -> Setup {
    let data = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let engine = engine(data.path());
    let new = NewProject {
        name: "p".into(),
        ..Default::default()
    };
    let project = engine
        .store
        .create_project(LOCAL_WORKSPACE, &new, "owner")
        .unwrap()
        .id;
    Setup {
        engine,
        data,
        work,
        project,
        admin: String::new(),
    }
}

impl Setup {
    async fn call(&self, key: &str, method: &str, body: Option<Value>) -> (StatusCode, Value) {
        let uri = format!("/v1/projects/{}/folder", self.project);
        call(&self.engine, key, method, &uri, body).await
    }

    fn folder(&self) -> Value {
        json!({"path": self.work.path()})
    }

    fn stored(&self) -> Option<String> {
        self.engine
            .store
            .project_folder(LOCAL_WORKSPACE, &self.project)
            .unwrap()
            .map(|folder| folder.path)
    }
}

#[tokio::test]
async fn an_admin_of_everything_sets_reads_and_clears_the_folder() {
    let s = setup();
    let real = std::fs::canonicalize(s.work.path()).unwrap();
    let (status, told) = s.call(&s.admin, "PUT", Some(s.folder())).await;
    assert_eq!(status, StatusCode::OK, "{told}");
    assert_eq!(told["path"], json!(real));
    let (status, told) = s.call(&s.admin, "GET", None).await;
    assert_eq!((status, &told["path"]), (StatusCode::OK, &json!(real)));
    let (status, _) = s.call(&s.admin, "DELETE", None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(s.stored(), None);
    let (_, told) = s.call(&s.admin, "GET", None).await;
    assert_eq!(told["path"], Value::Null);
}

#[tokio::test]
async fn a_lower_role_or_a_group_admin_cannot_touch_the_folder() {
    let s = setup();
    s.call(&s.admin, "PUT", Some(s.folder())).await;
    let stored = s.stored();
    for (name, groups, role) in [
        ("editor", &["*"], Role::Editor),
        ("group-admin", &["hr"], Role::Admin),
    ] {
        let key = key(&s.engine, name, groups, role);
        for (method, body) in [("GET", None), ("PUT", Some(s.folder())), ("DELETE", None)] {
            let (status, _) = s.call(&key, method, body).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{name} {method}");
        }
    }
    assert_eq!(s.stored(), stored);
}

#[tokio::test]
async fn a_caller_without_proof_changes_no_folder() {
    let s = open_server();
    let (status, _) = s.call("", "PUT", Some(s.folder())).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(s.stored(), None);
    let path = s.work.path().to_string_lossy();
    s.engine
        .store
        .set_project_folder(LOCAL_WORKSPACE, &s.project, &path, "owner")
        .unwrap();
    let (status, _) = s.call("", "DELETE", None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(s.stored().is_some());
}

#[tokio::test]
async fn only_the_full_path_of_a_folder_outside_lumen_is_taken() {
    let s = setup();
    let file = s.work.path().join("a.txt");
    std::fs::write(&file, "a").unwrap();
    for bad in [
        json!("."),
        json!(s.work.path().join("nowhere")),
        json!(file),
    ] {
        let (status, told) = s.call(&s.admin, "PUT", Some(json!({"path": bad}))).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{bad} {told}");
    }
    let (status, _) = s
        .call(&s.admin, "PUT", Some(json!({"path": s.data.path()})))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(s.stored(), None);
}

#[tokio::test]
async fn an_archived_project_keeps_its_folder_as_it_is() {
    let s = setup();
    let archived = ProjectChange {
        status: Some(ProjectStatus::Archived),
        ..Default::default()
    };
    s.engine
        .store
        .update_project(LOCAL_WORKSPACE, &s.project, &archived)
        .unwrap();
    let (status, _) = s.call(&s.admin, "PUT", Some(s.folder())).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(s.stored(), None);
}

#[tokio::test]
async fn an_archived_project_can_lose_its_folder() {
    let s = setup();
    let (status, _) = s.call(&s.admin, "PUT", Some(s.folder())).await;
    assert_eq!(status, StatusCode::OK);
    let archived = ProjectChange {
        status: Some(ProjectStatus::Archived),
        ..Default::default()
    };
    s.engine
        .store
        .update_project(LOCAL_WORKSPACE, &s.project, &archived)
        .unwrap();
    let (status, _) = s.call(&s.admin, "DELETE", None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(s.stored(), None);
}
