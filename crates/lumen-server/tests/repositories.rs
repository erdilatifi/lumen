use std::path::Path;
use std::process::Command;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use lumen_core::config::PipelineConfig;
use lumen_server::{Engine, ServerConfig};
use lumen_store::{DEFAULT_PROJECT, LOCAL_WORKSPACE, NewRepository, Role};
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

fn key(engine: &Engine, name: &str, role: Role) -> String {
    key_of(engine, name, role, "*")
}

fn key_of(engine: &Engine, name: &str, role: Role, group: &str) -> String {
    let key = lumen_server::api::guard::generate_key();
    let hash = lumen_server::api::guard::hash_key(&key);
    engine
        .store
        .insert_api_key(name, &key[..12], &hash, &[group.into()], Some(role))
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
    send(engine, Some(key), method, uri, body).await
}

async fn send(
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

fn checkout(dir: &Path, files: &[(&str, &str)]) {
    std::fs::create_dir_all(dir).unwrap();
    let ran = Command::new("git")
        .current_dir(dir)
        .args(["init", "--quiet", "--initial-branch=main"])
        .status()
        .unwrap();
    assert!(ran.success());
    for (name, text) in files {
        std::fs::write(dir.join(name), text).unwrap();
    }
}

async fn suggested(files: &[(&str, &str)]) -> Vec<String> {
    let data = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    checkout(work.path(), files);
    let engine = engine(data.path());
    let admin = key(&engine, "admin", Role::Admin);
    let added = add(&engine, &admin, work.path()).await;
    assert_eq!(added.0, StatusCode::CREATED, "{}", added.1);
    assert_eq!(added.1["main_branch"], "main");
    let uri = format!("/v1/repositories/{}", added.1["id"].as_str().unwrap());
    let (status, detail) = call(&engine, &admin, "GET", &uri, None).await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert_eq!(detail["confirmed"], json!([]));
    let found = detail["suggested"].as_array().unwrap();
    found
        .iter()
        .map(|one| {
            let argv: Vec<&str> = one["argv"]
                .as_array()
                .unwrap()
                .iter()
                .map(|a| a.as_str().unwrap())
                .collect();
            argv.join(" ")
        })
        .collect()
}

async fn add(engine: &Arc<Engine>, key: &str, path: &Path) -> (StatusCode, Value) {
    let uri = format!("/v1/projects/{DEFAULT_PROJECT}/repositories");
    let body = json!({ "path": path.to_string_lossy() });
    call(engine, key, "POST", &uri, Some(body)).await
}

#[tokio::test]
async fn commands_are_suggested_from_what_the_repository_holds() {
    assert_eq!(
        suggested(&[("Cargo.toml", "[package]")]).await,
        ["cargo build", "cargo test"]
    );
    let package = r#"{"scripts":{"test":"x","lint":"y","deploy":"z"}}"#;
    assert_eq!(
        suggested(&[("package.json", package), ("pnpm-lock.yaml", "")]).await,
        ["pnpm run test", "pnpm run lint"]
    );
    let project = "[tool.pytest.ini_options]\n[tool.ruff]\n[tool.mypy]\n";
    assert_eq!(
        suggested(&[("pyproject.toml", project), ("uv.lock", "")]).await,
        ["uv run pytest", "uv run ruff check .", "uv run mypy ."]
    );
    assert_eq!(
        suggested(&[("Cargo.toml", ""), ("package.json", package)]).await,
        ["cargo build", "cargo test", "npm run test", "npm run lint"]
    );
    assert!(suggested(&[]).await.is_empty());
}

#[tokio::test]
async fn a_folder_that_is_no_checkout_or_a_branch_that_is_not_there_is_refused() {
    let data = tempfile::tempdir().unwrap();
    let plain = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    checkout(work.path(), &[]);
    let engine = engine(data.path());
    let admin = key(&engine, "admin", Role::Admin);
    for path in [plain.path(), Path::new("relative"), &work.path().join("no")] {
        let (status, said) = add(&engine, &admin, path).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{said}");
    }
    let uri = format!("/v1/projects/{DEFAULT_PROJECT}/repositories");
    for branch in ["other", "main~0", "--help"] {
        let body = json!({ "path": work.path().to_string_lossy(), "main_branch": branch });
        let (status, said) = call(&engine, &admin, "POST", &uri, Some(body)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{said}");
    }
}

#[tokio::test]
async fn only_an_admin_adds_sees_or_confirms() {
    let data = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    checkout(work.path(), &[]);
    let engine = engine(data.path());
    let admin = key(&engine, "admin", Role::Admin);
    let editor = key(&engine, "editor", Role::Editor);
    assert_eq!(
        add(&engine, &editor, work.path()).await.0,
        StatusCode::FORBIDDEN
    );
    let (status, added) = add(&engine, &admin, work.path()).await;
    assert_eq!(status, StatusCode::CREATED, "{added}");
    let id = added["id"].as_str().unwrap();
    let one = format!("/v1/repositories/{id}");
    let commands = format!("{one}/commands");
    let all = format!("/v1/projects/{DEFAULT_PROJECT}/repositories");
    let argv = json!({ "argv": ["cargo", "test"] });
    let (status, confirmed) = call(&engine, &admin, "POST", &commands, Some(argv.clone())).await;
    assert_eq!(status, StatusCode::CREATED, "{confirmed}");
    let withdraw = format!("{commands}/{}", confirmed["id"].as_str().unwrap());
    for (method, uri, body) in [
        ("GET", &all, None),
        ("GET", &one, None),
        ("POST", &commands, Some(argv)),
        ("DELETE", &withdraw, None),
        ("DELETE", &one, None),
    ] {
        let (status, _) = call(&engine, &editor, method, uri, body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {uri}");
    }
    assert_eq!(
        call(&engine, &admin, "DELETE", &withdraw, None).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        call(&engine, &admin, "DELETE", &one, None).await.0,
        StatusCode::NO_CONTENT
    );
    assert!(work.path().join(".git").is_dir());
}

#[tokio::test]
async fn an_admin_key_of_someone_else_finds_no_repository() {
    let data = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    checkout(work.path(), &[]);
    let engine = engine(data.path());
    let admin = key(&engine, "admin", Role::Admin);
    let foreign = key_of(&engine, "foreign", Role::Admin, "other");
    let (status, added) = add(&engine, &admin, work.path()).await;
    assert_eq!(status, StatusCode::CREATED, "{added}");
    let one = format!("/v1/repositories/{}", added["id"].as_str().unwrap());
    let commands = format!("{one}/commands");
    let argv = json!({ "argv": ["cargo", "test"] });
    let (status, confirmed) = call(&engine, &admin, "POST", &commands, Some(argv)).await;
    assert_eq!(status, StatusCode::CREATED, "{confirmed}");
    let withdraw = format!("{commands}/{}", confirmed["id"].as_str().unwrap());
    let other = json!({ "argv": ["cargo", "run"] });
    for (method, uri, body) in [
        ("GET", &one, None),
        ("POST", &commands, Some(other)),
        ("DELETE", &withdraw, None),
        ("DELETE", &one, None),
    ] {
        let (status, said) = call(&engine, &foreign, method, uri, body).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {uri} {said}");
    }
    let (status, detail) = call(&engine, &admin, "GET", &one, None).await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert_eq!(detail["confirmed"], json!([confirmed]));
}

#[tokio::test]
async fn adding_needs_the_caller_to_show_who_it_is() {
    let data = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    checkout(work.path(), &[]);
    let engine = engine(data.path());
    let all = format!("/v1/projects/{DEFAULT_PROJECT}/repositories");
    let folder = json!({ "path": work.path().to_string_lossy() });
    let (status, said) = send(&engine, None, "POST", &all, Some(folder)).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{said}");
    let admin = key(&engine, "admin", Role::Admin);
    let (status, added) = add(&engine, &admin, work.path()).await;
    assert_eq!(status, StatusCode::CREATED, "{added}");
}

#[tokio::test]
async fn confirming_needs_the_caller_to_show_who_it_is() {
    let data = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    checkout(work.path(), &[]);
    let engine = engine(data.path());
    let new = NewRepository {
        project_id: DEFAULT_PROJECT.into(),
        path: work.path().to_string_lossy().into_owned(),
        main_branch: "main".into(),
    };
    let repository = engine
        .store
        .add_repository(LOCAL_WORKSPACE, &new, "owner")
        .unwrap();
    let commands = format!("/v1/repositories/{}/commands", repository.id);
    let argv = json!({ "argv": ["cargo", "test"] });
    let (status, said) = send(&engine, None, "POST", &commands, Some(argv.clone())).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{said}");
    let confirmed = engine
        .store
        .confirmed_commands(LOCAL_WORKSPACE, &repository.id);
    assert!(confirmed.unwrap().is_empty());
    let admin = key(&engine, "admin", Role::Admin);
    let (status, said) = call(&engine, &admin, "POST", &commands, Some(argv)).await;
    assert_eq!(status, StatusCode::CREATED, "{said}");
}
