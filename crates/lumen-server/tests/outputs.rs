use std::path::Path;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use lumen_core::config::PipelineConfig;
use lumen_server::{Engine, ServerConfig};
use lumen_store::{LOCAL_WORKSPACE, MadeBy, NewOutput, NewProject, NewVersion, OutputKind, Role};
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

async fn send(
    engine: &Arc<Engine>,
    key: Option<&str>,
    method: &str,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, String, String) {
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
    let file = response
        .headers()
        .get("content-disposition")
        .map(|v| v.to_str().unwrap().to_owned())
        .unwrap_or_default();
    let bytes = axum::body::to_bytes(response.into_body(), 64 << 20)
        .await
        .unwrap();
    (status, file, String::from_utf8(bytes.to_vec()).unwrap())
}

async fn call(
    engine: &Arc<Engine>,
    key: Option<&str>,
    method: &str,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let (status, _, text) = send(engine, key, method, uri, body).await;
    (status, serde_json::from_str(&text).unwrap_or(Value::Null))
}

fn saved(e: &Engine, project: &str, kind: OutputKind, content: &str, by: &str) -> (String, String) {
    let new = NewOutput {
        project_id: project.into(),
        kind,
        title: "Trip plan".into(),
        first: NewVersion {
            content: content.into(),
            made_by: MadeBy::Model,
            ..NewVersion::default()
        },
        ..NewOutput::default()
    };
    let made = e.store.create_output(LOCAL_WORKSPACE, &new, by).unwrap();
    (made.id, made.current_version_id)
}

#[tokio::test]
async fn a_result_is_changed_compared_and_restored_and_no_text_is_lost() {
    let dir = tempfile::tempdir().unwrap();
    let e = engine(dir.path());
    let (id, first) = saved(&e, "default", OutputKind::Document, "a\nb", "owner");
    let uri = format!("/v1/outputs/{id}");
    let change = |after: &str, content: &str| Some(json!({"after": after, "content": content}));

    let (status, mine) = call(
        &e,
        None,
        "POST",
        &format!("{uri}/versions"),
        change(&first, "a\nc"),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{mine}");
    assert_eq!(mine["version"]["made_by"], "user");
    assert_eq!(mine["version"]["number"], 2);
    assert_eq!(call(&e, None, "GET", &uri, None).await.1, mine);
    let second = mine["version"]["id"].as_str().unwrap();

    let (status, _) = call(
        &e,
        None,
        "POST",
        &format!("{uri}/versions"),
        change(&first, "late"),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    let (_, both) = call(
        &e,
        None,
        "GET",
        &format!("{uri}/compare?from={first}&to={second}"),
        None,
    )
    .await;
    assert_eq!(
        both["lines"],
        json!([{"change": "same", "text": "a"}, {"change": "removed", "text": "b"}, {"change": "added", "text": "c"}])
    );
    assert_eq!(both["from"]["made_by"], "model");

    let (status, back) = call(
        &e,
        None,
        "POST",
        &format!("{uri}/versions/{first}/restore"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(back["content"], "a\nb");
    let (_, versions) = call(&e, None, "GET", &format!("{uri}/versions"), None).await;
    assert_eq!(versions.as_array().unwrap().len(), 3);
    let (_, kept) = call(&e, None, "GET", &format!("{uri}/versions/{second}"), None).await;
    assert_eq!(kept["content"], "a\nc");

    let (status, _) = call(&e, None, "DELETE", &uri, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(
        call(&e, None, "GET", "/v1/outputs", None).await.1,
        json!([])
    );
}

#[tokio::test]
async fn a_result_is_exported_as_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let e = engine(dir.path());
    let table = "| a | b |\n|---|---|\n| 1 | 2 |";
    let (id, _) = saved(&e, "default", OutputKind::Table, table, "owner");
    let export = |id: &str, format: &str| format!("/v1/outputs/{id}/export?format={format}");
    let (status, file, text) = send(&e, None, "GET", &export(&id, "csv"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(file, "attachment; filename=\"Trip-plan.csv\"");
    assert_eq!(
        text,
        "a,b\r\n1,2\r\nWritten by the AI model and not checked.\r\n"
    );
    let (_, file, text) = send(&e, None, "GET", &export(&id, "markdown"), None).await;
    assert_eq!(file, "attachment; filename=\"Trip-plan.md\"");
    assert_eq!(
        text,
        format!("# Trip plan\n\n{table}\n\n*Written by the AI model and not checked.*\n")
    );
    let (id, _) = saved(&e, "default", OutputKind::Document, "text", "owner");
    for format in ["csv", "pdf"] {
        let (status, _, _) = send(&e, None, "GET", &export(&id, format), None).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{format}");
    }
}

#[tokio::test]
async fn a_text_over_the_limit_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let e = engine(dir.path());
    let (id, first) = saved(&e, "default", OutputKind::Document, "a", "owner");
    let long = "x".repeat(lumen_server::api::outputs::MAX_OUTPUT_BYTES + 1);
    let body = Some(json!({"after": first, "content": long}));
    let (status, _) = call(
        &e,
        None,
        "POST",
        &format!("/v1/outputs/{id}/versions"),
        body,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_key_without_rights_sees_and_changes_no_result() {
    let dir = tempfile::tempdir().unwrap();
    let e = engine(dir.path());
    let ana = key(&e, "ana", &["team"], Role::Editor);
    let bob = key(&e, "bob", &["team"], Role::Admin);
    let root = key(&e, "root", &["*"], Role::Reader);
    let (ana, bob, root) = (Some(ana.as_str()), Some(bob.as_str()), Some(root.as_str()));
    let (_, project) = call(
        &e,
        ana,
        "POST",
        "/v1/projects",
        Some(json!({"name": "Private"})),
    )
    .await;
    let project = project["id"].as_str().unwrap();
    let owner = |p: &Value| p["created_by"].as_str().unwrap().to_owned();
    let hers = owner(
        &call(&e, ana, "GET", &format!("/v1/projects/{project}"), None)
            .await
            .1,
    );
    let (id, first) = saved(&e, project, OutputKind::Table, "| a |", &hers);
    let (foreign, _) = saved(&e, project, OutputKind::Table, "| b |", "owner");
    let second = e
        .store
        .add_output_version(LOCAL_WORKSPACE, &id, &NewVersion::default(), &hers)
        .unwrap()
        .current_version_id;

    let list = format!("/v1/outputs?project_id={project}");
    let (_, seen) = call(&e, ana, "GET", &list, None).await;
    let seen: Vec<&str> = seen
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["id"].as_str().unwrap())
        .collect();
    assert_eq!(seen, [id.as_str()]);
    assert_eq!(
        call(&e, bob, "GET", &list, None).await.0,
        StatusCode::NOT_FOUND
    );

    let reads = |id: &str| {
        [
            format!("/v1/outputs/{id}"),
            format!("/v1/outputs/{id}/versions"),
            format!("/v1/outputs/{id}/versions/{first}"),
            format!("/v1/outputs/{id}/compare?from={first}&to={second}"),
            format!("/v1/outputs/{id}/export?format=csv"),
        ]
    };
    let changes = |id: &str| {
        [
            (
                "POST",
                format!("/v1/outputs/{id}/versions"),
                Some(json!({"after": second, "content": "x"})),
            ),
            (
                "POST",
                format!("/v1/outputs/{id}/versions/{first}/restore"),
                None,
            ),
            ("DELETE", format!("/v1/outputs/{id}"), None),
        ]
    };
    for uri in reads(&id) {
        assert_eq!(
            send(&e, bob, "GET", &uri, None).await.0,
            StatusCode::NOT_FOUND,
            "{uri}"
        );
        assert_eq!(
            send(&e, root, "GET", &uri, None).await.0,
            StatusCode::OK,
            "{uri}"
        );
        assert_eq!(
            send(&e, ana, "GET", &uri, None).await.0,
            StatusCode::OK,
            "{uri}"
        );
    }
    for uri in reads(&foreign) {
        assert_eq!(
            send(&e, ana, "GET", &uri, None).await.0,
            StatusCode::NOT_FOUND,
            "{uri}"
        );
    }
    for (method, uri, body) in changes(&id) {
        assert_eq!(
            call(&e, bob, method, &uri, body.clone()).await.0,
            StatusCode::NOT_FOUND,
            "{uri}"
        );
        assert_eq!(
            call(&e, root, method, &uri, body).await.0,
            StatusCode::FORBIDDEN,
            "{uri}"
        );
    }
    for (method, uri, body) in changes(&foreign) {
        assert_eq!(
            call(&e, ana, method, &uri, body).await.0,
            StatusCode::NOT_FOUND,
            "{uri}"
        );
    }
    assert_eq!(
        e.store.output_versions(LOCAL_WORKSPACE, &id).unwrap().len(),
        2
    );
}

#[tokio::test]
async fn results_of_another_workspace_are_reached_by_no_route() {
    const OTHER: &str = "other";
    let dir = tempfile::tempdir().unwrap();
    let e = engine(dir.path());
    let rows = rusqlite::Connection::open(dir.path().join("lumen.db")).unwrap();
    rows.execute(
            "INSERT INTO workspaces (id, name, created_by, created_at, updated_at) VALUES (?1, 'Other', 'owner', 1, 1)",
            [OTHER],
        )
        .unwrap();
    let new = NewProject {
        name: "Theirs".into(),
        ..NewProject::default()
    };
    let project = e.store.create_project(OTHER, &new, "owner").unwrap().id;
    let new = NewOutput {
        project_id: project.clone(),
        title: "Theirs".into(),
        ..NewOutput::default()
    };
    let made = e.store.create_output(OTHER, &new, "owner").unwrap();
    let (id, first) = (made.id, made.current_version_id);
    let second = e
        .store
        .add_output_version(OTHER, &id, &NewVersion::default(), "owner")
        .unwrap()
        .current_version_id;

    rows.execute("UPDATE outputs SET project_id = 'default'", [])
        .unwrap();

    let (status, mine) = call(&e, None, "GET", "/v1/outputs", None).await;
    assert_eq!((status, mine), (StatusCode::OK, json!([])));
    let output = format!("/v1/outputs/{id}");
    for (method, uri, body) in [
        ("GET", format!("/v1/outputs?project_id={project}"), None),
        ("GET", output.clone(), None),
        ("GET", format!("{output}/versions"), None),
        ("GET", format!("{output}/versions/{first}"), None),
        (
            "GET",
            format!("{output}/compare?from={first}&to={second}"),
            None,
        ),
        ("GET", format!("{output}/export?format=markdown"), None),
        (
            "POST",
            format!("{output}/versions"),
            Some(json!({"after": second, "content": "x"})),
        ),
        ("POST", format!("{output}/versions/{first}/restore"), None),
        ("DELETE", output.clone(), None),
    ] {
        let (status, _) = call(&e, None, method, &uri, body).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {uri}");
    }
    assert_eq!(e.store.output_versions(OTHER, &id).unwrap().len(), 2);
}
