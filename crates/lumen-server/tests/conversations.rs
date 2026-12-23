use std::path::Path;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use lumen_core::config::PipelineConfig;
use lumen_core::events::StageTimings;
use lumen_core::types::LlmPolicy;
use lumen_server::{Engine, ServerConfig};
use lumen_store::{
    DEFAULT_PROJECT, LOCAL_WORKSPACE, MessageRole, MessageStatus, NewMessage, Part, Role,
    TraceRecord,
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

async fn made(engine: &Arc<Engine>, key: Option<&str>, uri: &str, body: Value) -> String {
    let (status, made) = call(engine, key, "POST", uri, Some(body)).await;
    assert_eq!(status, StatusCode::CREATED, "{made}");
    made["id"].as_str().unwrap().to_owned()
}

async fn listed(engine: &Arc<Engine>, key: Option<&str>, uri: &str) -> Vec<String> {
    let (status, list) = call(engine, key, "GET", uri, None).await;
    assert_eq!(status, StatusCode::OK, "{uri} {list}");
    let mut ids: Vec<String> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["id"].as_str().unwrap().to_owned())
        .collect();
    ids.sort();
    ids
}

#[tokio::test]
async fn a_conversation_is_made_found_renamed_archived_and_deleted() {
    let dir = tempfile::tempdir().unwrap();
    let e = engine(dir.path());
    let (status, c) = call(&e, None, "POST", "/v1/conversations", Some(json!({}))).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(c["project_id"], DEFAULT_PROJECT);
    assert_eq!(c["status"], "active");
    assert_eq!(c["title"], "");
    let id = c["id"].as_str().unwrap();
    let uri = format!("/v1/conversations/{id}");
    let project = made(&e, None, "/v1/projects", json!({"name": "Garden"})).await;
    let other = made(
        &e,
        None,
        "/v1/conversations",
        json!({"project_id": project, "title": "Roses"}),
    )
    .await;

    let (status, renamed) = call(
        &e,
        None,
        "PATCH",
        &uri,
        Some(json!({"title": " Tulips & more "})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(renamed["title"], "Tulips & more");
    assert_eq!(call(&e, None, "GET", &uri, None).await.1, renamed);

    let mut both = vec![id.to_owned(), other.clone()];
    both.sort();
    assert_eq!(listed(&e, None, "/v1/conversations").await, both);
    let in_garden = format!("/v1/conversations?project_id={project}");
    assert_eq!(listed(&e, None, &in_garden).await, [other.as_str()]);
    assert_eq!(listed(&e, None, "/v1/conversations?q=TULIP").await, [id]);
    assert_eq!(listed(&e, None, "/v1/conversations?limit=1").await.len(), 1);

    let archive = Some(json!({"status": "archived"}));
    let (status, _) = call(&e, None, "PATCH", &uri, archive).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        listed(&e, None, "/v1/conversations?status=archived").await,
        [id]
    );
    assert_eq!(
        listed(&e, None, "/v1/conversations?status=active").await,
        [other.as_str()]
    );

    let (status, _) = call(&e, None, "DELETE", &uri, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    for (method, uri, body) in [
        ("GET", uri.clone(), None),
        ("GET", format!("{uri}/messages"), None),
        ("PATCH", uri.clone(), Some(json!({"title": "x"}))),
        ("DELETE", uri.clone(), None),
    ] {
        let (status, _) = call(&e, None, method, &uri, body).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {uri}");
    }
    assert_eq!(
        listed(&e, None, "/v1/conversations").await,
        [other.as_str()]
    );

    let (status, _) = call(&e, None, "DELETE", &format!("/v1/projects/{project}"), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(listed(&e, None, "/v1/conversations").await.is_empty());
}

#[tokio::test]
async fn requests_that_make_no_sense_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let e = engine(dir.path());
    let long = "x".repeat(201);
    let id = made(&e, None, "/v1/conversations", json!({})).await;
    let uri = format!("/v1/conversations/{id}");
    for (method, uri, body, expected) in [
        (
            "POST",
            "/v1/conversations",
            Some(json!({"title": long})),
            400,
        ),
        ("PATCH", uri.as_str(), Some(json!({"title": long})), 400),
        (
            "POST",
            "/v1/conversations",
            Some(json!({"project_id": "none"})),
            404,
        ),
        ("GET", "/v1/conversations?project_id=none", None, 404),
        ("GET", "/v1/conversations?status=lost", None, 400),
        ("GET", "/v1/conversations/none", None, 404),
    ] {
        let (status, problem) = call(&e, None, method, uri, body).await;
        assert_eq!(status.as_u16(), expected, "{method} {uri}");
        assert_eq!(problem["status"], expected, "{method} {uri}");
    }
}

#[tokio::test]
async fn messages_come_back_in_order_with_their_answers_and_traces() {
    let dir = tempfile::tempdir().unwrap();
    let e = engine(dir.path());
    let id = made(&e, None, "/v1/conversations", json!({})).await;
    let add = |new: NewMessage| {
        e.store
            .add_message(LOCAL_WORKSPACE, &id, &new, "owner")
            .unwrap()
    };
    let question = add(NewMessage {
        parts: vec![Part::text("why?")],
        ..NewMessage::default()
    });
    let answer = |status| NewMessage {
        parent_id: Some(question.id.clone()),
        role: MessageRole::Assistant,
        parts: vec![Part::text("because")],
        status,
        ..NewMessage::default()
    };
    let first = add(answer(MessageStatus::Stopped));
    let second = add(answer(MessageStatus::Done));
    let trace: TraceRecord = serde_json::from_value(json!({
        "id": "t1", "collection_id": null, "index_id": null, "kind": "answer", "origin": "api",
        "query": "why?", "answer": "because", "model": null, "provider": null,
        "prompt_version": null, "prompt_text": null, "timings": StageTimings::default(), "tokens_in": 0,
        "tokens_out": 0, "confidence": null, "abstained": false, "status": "verified",
        "hits": [], "sources": [], "claims": [], "created_at": 1
    }))
    .unwrap();
    e.store.insert_trace(&trace).unwrap();
    e.store
        .link_trace(LOCAL_WORKSPACE, &second.id, "t1")
        .unwrap();

    let uri = format!("/v1/conversations/{id}/messages");
    let (status, messages) = call(&e, None, "GET", &uri, None).await;
    assert_eq!(status, StatusCode::OK);
    let ids: Vec<&str> = messages
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, [&question.id, &first.id, &second.id]);
    assert_eq!(messages[0]["role"], "user");
    assert_eq!(messages[0]["parts"][0]["text"], "why?");
    assert_eq!(messages[1]["status"], "stopped");
    assert_eq!(messages[1]["trace_ids"], json!([]));
    assert_eq!(messages[2]["parent_id"], json!(question.id));
    assert_eq!(messages[2]["trace_ids"], json!(["t1"]));
}

#[tokio::test]
async fn a_key_without_rights_sees_and_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let e = engine(dir.path());
    let ana = key(&e, "ana", &["team"], Role::Editor);
    let bob = key(&e, "bob", &["team"], Role::Admin);
    let root = key(&e, "root", &["*"], Role::Admin);
    let ana = Some(ana.as_str());
    let bob = Some(bob.as_str());
    let root = Some(root.as_str());

    let project = made(&e, ana, "/v1/projects", json!({"name": "Private"})).await;
    let named = json!({"project_id": project, "title": "Secret plan"});
    let chat = made(&e, ana, "/v1/conversations", named.clone()).await;
    let roots = made(&e, root, "/v1/conversations", named.clone()).await;

    assert_eq!(
        listed(&e, ana, "/v1/conversations").await,
        [chat.as_str()],
        "a conversation of another key in her project stays hidden"
    );
    assert_eq!(listed(&e, ana, "/v1/projects").await, [project.as_str()]);
    let everything = listed(&e, root, "/v1/conversations").await;
    assert_eq!(everything.len(), 2);

    assert!(listed(&e, bob, "/v1/projects").await.is_empty());
    assert!(listed(&e, bob, "/v1/conversations").await.is_empty());
    assert!(
        listed(&e, bob, "/v1/conversations?q=secret")
            .await
            .is_empty()
    );
    e.store
        .create_collection("docs", LlmPolicy::LocalOnly)
        .unwrap();

    let p = format!("/v1/projects/{project}");
    let c = format!("/v1/conversations/{chat}");
    let r = format!("/v1/conversations/{roots}");
    let hidden = [
        (bob, "GET", p.clone(), None),
        (bob, "PATCH", p.clone(), Some(json!({"name": "Mine"}))),
        (bob, "DELETE", p.clone(), None),
        (bob, "GET", format!("{p}/collections"), None),
        (
            bob,
            "POST",
            format!("{p}/collections"),
            Some(json!({"display_name": "Files"})),
        ),
        (
            bob,
            "PUT",
            format!("{p}/collections/docs"),
            Some(json!({"access": "read"})),
        ),
        (bob, "DELETE", format!("{p}/collections/docs"), None),
        (
            bob,
            "GET",
            format!("/v1/conversations?project_id={project}"),
            None,
        ),
        (bob, "POST", "/v1/conversations".into(), Some(named)),
        (bob, "POST", "/v1/conversations".into(), Some(json!({}))),
        (bob, "GET", c.clone(), None),
        (bob, "GET", format!("{c}/messages"), None),
        (bob, "PATCH", c.clone(), Some(json!({"title": "Mine"}))),
        (bob, "DELETE", c.clone(), None),
        (ana, "GET", r.clone(), None),
        (ana, "GET", format!("{r}/messages"), None),
        (ana, "DELETE", r.clone(), None),
    ];
    for (caller, method, uri, body) in hidden {
        let (status, problem) = call(&e, caller, method, &uri, body).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {uri}");
        assert!(!problem.to_string().contains("Secret"), "{method} {uri}");
        assert!(!problem.to_string().contains("Private"), "{method} {uri}");
    }
    let (_, kept) = call(&e, ana, "GET", &c, None).await;
    assert_eq!(kept["title"], "Secret plan");
    assert_eq!(call(&e, ana, "GET", &p, None).await.1["name"], "Private");
}

#[tokio::test]
async fn a_reader_reads_everything_it_may_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let e = engine(dir.path());
    let id = made(&e, None, "/v1/conversations", json!({"title": "Kept"})).await;
    let project = made(&e, None, "/v1/projects", json!({"name": "Kept"})).await;
    let reader = key(&e, "reader", &["*"], Role::Reader);
    let reader = Some(reader.as_str());
    let c = format!("/v1/conversations/{id}");
    let p = format!("/v1/projects/{project}");
    for uri in [&c, &format!("{c}/messages"), &p] {
        let (status, _) = call(&e, reader, "GET", uri, None).await;
        assert_eq!(status, StatusCode::OK, "{uri}");
    }
    for (method, uri, body) in [
        ("POST", "/v1/conversations", Some(json!({}))),
        ("PATCH", c.as_str(), Some(json!({"title": "x"}))),
        ("DELETE", c.as_str(), None),
        ("POST", "/v1/projects", Some(json!({"name": "x"}))),
        ("PATCH", p.as_str(), Some(json!({"name": "x"}))),
        (
            "POST",
            &format!("{p}/collections"),
            Some(json!({"display_name": "Files"})),
        ),
        ("DELETE", p.as_str(), None),
    ] {
        let (status, _) = call(&e, reader, method, uri, body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {uri}");
    }
    assert_eq!(call(&e, reader, "GET", &c, None).await.1["title"], "Kept");
}

#[tokio::test]
async fn a_project_links_only_collections_its_caller_may_read() {
    let dir = tempfile::tempdir().unwrap();
    let e = engine(dir.path());
    for name in ["open", "hr"] {
        e.store
            .create_collection(name, LlmPolicy::LocalOnly)
            .unwrap();
    }
    let hr = e.store.collection("hr").unwrap().unwrap();
    e.store.set_read_groups(&hr.id, &["hr".into()]).unwrap();
    let ana = key(&e, "ana", &["team"], Role::Editor);
    let root = key(&e, "root", &["*"], Role::Admin);
    let (ana, root) = (Some(ana.as_str()), Some(root.as_str()));
    let project = made(&e, ana, "/v1/projects", json!({"name": "P"})).await;
    let links = format!("/v1/projects/{project}/collections");
    let read = Some(json!({"access": "read"}));

    let (status, _) = call(&e, ana, "PUT", &format!("{links}/open"), read.clone()).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = call(&e, ana, "PUT", &format!("{links}/hr"), read.clone()).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = call(&e, root, "PUT", &format!("{links}/hr"), read).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let names = |list: Value| -> Vec<String> {
        list.as_array()
            .unwrap()
            .iter()
            .map(|l| l["collection"]["name"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(names(call(&e, ana, "GET", &links, None).await.1), ["open"]);
    assert_eq!(names(call(&e, root, "GET", &links, None).await.1).len(), 2);

    let (status, _) = call(&e, ana, "DELETE", &format!("{links}/open"), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = call(&e, ana, "DELETE", &format!("{links}/open"), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(e.store.collection("open").unwrap().is_some());

    let policy = Some(json!({"llm_policy": "remote_allowed"}));
    let uri = format!("/v1/projects/{project}");
    let (status, _) = call(&e, ana, "PATCH", &uri, policy).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a_collection_made_for_a_project_is_in_no_other_project_and_keeps_its_rules() {
    let dir = tempfile::tempdir().unwrap();
    let e = engine(dir.path());
    let ana = key(&e, "ana", &["team"], Role::Editor);
    let bob = key(&e, "bob", &["sales"], Role::Editor);
    let (ana, bob) = (Some(ana.as_str()), Some(bob.as_str()));
    let new = json!({"name": "P", "llm_policy": "no_llm"});
    let project = made(&e, ana, "/v1/projects", new).await;
    let uri = format!("/v1/projects/{project}/collections");
    let files = Some(json!({"display_name": " Files "}));
    let (status, files) = call(&e, ana, "POST", &uri, files).await;
    assert_eq!(status, StatusCode::CREATED, "{files}");
    assert_eq!(files["display_name"], "Files");
    assert_eq!(files["access"], "write");
    assert_eq!(files["collection"]["llm_policy"], "no_llm");
    let id = files["collection"]["id"].as_str().unwrap();
    let in_my_work = e
        .store
        .project_collections(LOCAL_WORKSPACE, DEFAULT_PROJECT)
        .unwrap();
    assert!(in_my_work.is_empty());
    let collection = format!("/v1/collections/{id}");
    let (status, _) = call(&e, ana, "GET", &collection, None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = call(&e, bob, "GET", &collection, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let named = json!({"display_name": "Open", "llm_policy": "local_only"});
    let (_, named) = call(&e, ana, "POST", &uri, Some(named)).await;
    assert_eq!(named["collection"]["llm_policy"], "local_only");
    let nameless = Some(json!({"display_name": " "}));
    let (status, _) = call(&e, ana, "POST", &uri, nameless).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}
