use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::Body;
use axum::extract::State;
use axum::http::{Request, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use lumen_core::config::PipelineConfig;
use lumen_llm::ProviderConfig;
use lumen_server::starters::load_starters;
use lumen_server::{Engine, ServerConfig};
use lumen_store::Role;
use serde_json::{Value, json};
use tower::ServiceExt;

const LEASE: &str =
    "The tenant can end the lease with a notice period of three months. The rent is 900 euros.";
const OFFER: &str =
    "The tenant can end the offer with a notice period of six months. The rent is 750 euros.";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Model {
    Good,
    WithoutTools,
    Broken,
    Data,
    Empty,
    Cut,
    Slip,
    Slow,
}

const WRITING: Duration = Duration::from_millis(400);

type Heard = Arc<Mutex<Vec<Value>>>;

fn good_reply(system: &str) -> &'static str {
    if system.contains("one Markdown table") {
        "```markdown\n| Point | lease.md | offer.md |\n| --- | --- | --- |\n| Notice | three months [S1] | six months [S2] |\n```"
    } else if system.contains("a Markdown checklist") {
        "<think>steps</think>\n## First\n- [ ] Read the lease [S1]\n- [ ] Give notice"
    } else if system.contains("You change one text") {
        "Changed text [S1]"
    } else {
        "The tenant can end the lease with a notice period of three months. [S1]"
    }
}

async fn reply(State((model, heard)): State<(Model, Heard)>, Json(body): Json<Value>) -> Response {
    heard.lock().unwrap().push(body.clone());
    let calls = heard.lock().unwrap().len();
    if body.get("tools").is_some() && model != Model::Good {
        return (StatusCode::BAD_REQUEST, "this model has no tools").into_response();
    }
    if model == Model::Slow {
        tokio::time::sleep(WRITING).await;
    }
    let system = body["messages"][0]["content"].as_str().unwrap();
    let text = match model {
        Model::Good | Model::WithoutTools | Model::Cut | Model::Slow => good_reply(system),
        Model::Slip if calls > 1 => good_reply(system),
        Model::Broken | Model::Slip => "Sure! Zebras paint quarterly invoices underwater. [S99]",
        Model::Data => "{\"name\": \"write\", \"arguments\": {",
        Model::Empty => "",
    };
    let piece = json!({"choices": [{"delta": {"content": text}}]});
    let end = match model {
        Model::Cut => "",
        _ => "data: [DONE]\n\n",
    };
    (
        [("content-type", "text/event-stream")],
        format!("data: {piece}\n\n{end}"),
    )
        .into_response()
}

async fn fake(model: Model) -> (ProviderConfig, Heard) {
    let heard = Heard::default();
    let app = Router::new()
        .route("/v1/chat/completions", post(reply))
        .with_state((model, heard.clone()));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base_url = format!("http://{}/v1", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let config = serde_json::from_value(json!({
        "name": "fake", "base_url": base_url, "model": "m", "local": true
    }));
    (config.unwrap(), heard)
}

fn engine(dir: &Path, providers: Vec<ProviderConfig>) -> Arc<Engine> {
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
        providers,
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

struct Files {
    project: String,
    collection: String,
    documents: Vec<String>,
}

async fn with_files(e: &Arc<Engine>, policy: &str) -> Files {
    let new = json!({"name": "Flat", "llm_policy": policy});
    let (status, project) = call(e, None, "POST", "/v1/projects", Some(new)).await;
    assert_eq!(status, StatusCode::CREATED, "{project}");
    let project = project["id"].as_str().unwrap().to_owned();
    let uri = format!("/v1/projects/{project}/collections");
    let (_, made) = call(
        e,
        None,
        "POST",
        &uri,
        Some(json!({"display_name": "Files"})),
    )
    .await;
    let collection = made["collection"]["id"].as_str().unwrap().to_owned();
    let uri = format!("/v1/collections/{collection}");
    let files = json!({"files": [{"name": "lease.md", "text": LEASE}, {"name": "offer.md", "text": OFFER}]});
    let (status, _) = call(e, None, "POST", &format!("{uri}/upload"), Some(files)).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let mut read = false;
    for _ in 0..200 {
        let (_, jobs) = call(e, None, "GET", "/v1/jobs", None).await;
        let jobs = jobs.as_array().unwrap();
        read = jobs.iter().all(|j| j["status"] == "succeeded");
        if read {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(read, "the files were not read");
    let (_, documents) = call(e, None, "GET", &format!("{uri}/documents"), None).await;
    let mut documents: Vec<(String, String)> = documents
        .as_array()
        .unwrap()
        .iter()
        .map(|d| (d["uri"].to_string(), d["id"].as_str().unwrap().to_owned()))
        .collect();
    documents.sort();
    assert_eq!(documents.len(), 2);
    Files {
        project,
        collection,
        documents: documents.into_iter().map(|(_, id)| id).collect(),
    }
}

const SIX: [(&str, &str, &str); 6] = [
    ("ask-documents", "question", "document"),
    ("research-topic", "topic", "document"),
    ("compare-files", "aspect", "table"),
    ("write-report", "topic", "document"),
    ("learn-subject", "subject", "document"),
    ("plan-project", "goal", "checklist"),
];

const WISH: &str = "What is the notice period of the lease?";

fn asked(files: &Files, id: &str, field: &str) -> Value {
    let chosen = matches!(id, "research-topic" | "compare-files");
    let documents = if chosen { &files.documents[..] } else { &[] };
    json!({"project_id": files.project, "fields": {field: WISH}, "document_ids": documents})
}

async fn run(e: &Arc<Engine>, id: &str, body: Value) -> (StatusCode, Value) {
    call(
        e,
        None,
        "POST",
        &format!("/v1/starters/{id}/run"),
        Some(body),
    )
    .await
}

async fn saved(e: &Arc<Engine>, files: &Files) -> usize {
    let uri = format!("/v1/outputs?project_id={}", files.project);
    call(e, None, "GET", &uri, None)
        .await
        .1
        .as_array()
        .unwrap()
        .len()
}

#[tokio::test]
async fn the_six_shipped_starters_are_listed_in_order_without_their_instructions() {
    let dir = tempfile::tempdir().unwrap();
    let e = engine(dir.path(), Vec::new());
    let (status, list) = call(&e, None, "GET", "/v1/starters", None).await;
    assert_eq!(status, StatusCode::OK, "{list}");
    let ids: Vec<&str> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, SIX.map(|(id, _, _)| id));
    assert!(list[1].get("instructions").is_none());
}

#[tokio::test]
async fn every_starter_ends_in_a_saved_result_with_a_good_model_and_with_one_without_tools() {
    for model in [Model::Good, Model::WithoutTools] {
        let dir = tempfile::tempdir().unwrap();
        let (provider, _) = fake(model).await;
        let e = engine(dir.path(), vec![provider]);
        let files = with_files(&e, "local_only").await;
        for (id, field, kind) in SIX {
            let (status, made) = run(&e, id, asked(&files, id, field)).await;
            assert_eq!(status, StatusCode::CREATED, "{model:?} {id} {made}");
            assert_eq!(made["output"]["kind"], kind, "{id}");
            assert_eq!(made["version"]["made_by"], "model", "{id}");
            assert!(
                made["output"]["title"]
                    .as_str()
                    .unwrap()
                    .contains("notice period")
            );
            let content = made["content"].as_str().unwrap();
            assert!(content.contains("## Sources\n\n- S1: "), "{id} {content}");
            assert!(
                !content.contains("<think>") && !content.contains("```"),
                "{content}"
            );
            let uri = format!("/v1/outputs/{}", made["output"]["id"].as_str().unwrap());
            let (_, stored) = call(&e, None, "GET", &uri, None).await;
            assert_eq!(stored["content"], made["content"]);
            let state = if id == "ask-documents" {
                "checked"
            } else {
                "not_checked"
            };
            assert_eq!(stored["version"]["checked"], state, "{id}");
            assert_eq!(stored["version"]["llm_policy"], "local_only", "{id}");
        }
        assert_eq!(saved(&e, &files).await, 6);
    }
}

#[tokio::test]
async fn a_model_with_broken_output_never_leaves_a_false_table_or_a_false_source() {
    let dir = tempfile::tempdir().unwrap();
    let (provider, _) = fake(Model::Broken).await;
    let e = engine(dir.path(), vec![provider]);
    let files = with_files(&e, "local_only").await;
    for (id, field, kind) in SIX {
        let (status, made) = run(&e, id, asked(&files, id, field)).await;
        if id == "ask-documents" {
            assert_eq!(status, StatusCode::NOT_FOUND, "{made}");
            continue;
        }
        assert_eq!(status, StatusCode::CREATED, "{id} {made}");
        assert_eq!(made["output"]["kind"], "document", "{id}");
        assert!(!made["content"].as_str().unwrap().contains("S99"), "{made}");
        let notes = made["notes"].to_string();
        assert_eq!(made["version"]["checked"], "not_checked", "{made}");
        assert!(notes.contains("a source that does not exist"), "{notes}");
        assert_eq!(
            notes.contains("kept as plain text"),
            kind != "document",
            "{id} {notes}"
        );
    }
}

#[tokio::test]
async fn a_reply_that_is_no_text_saves_nothing() {
    for model in [Model::Data, Model::Empty, Model::Cut] {
        let dir = tempfile::tempdir().unwrap();
        let (provider, _) = fake(model).await;
        let e = engine(dir.path(), vec![provider]);
        let files = with_files(&e, "local_only").await;
        for (id, field, _) in &SIX[1..] {
            let (status, problem) = run(&e, id, asked(&files, id, field)).await;
            assert_eq!(status, StatusCode::BAD_GATEWAY, "{model:?} {id} {problem}");
        }
        assert_eq!(saved(&e, &files).await, 0, "{model:?}");
    }
}

#[tokio::test]
async fn a_stopped_run_saves_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (provider, heard) = fake(Model::Slow).await;
    let e = engine(dir.path(), vec![provider]);
    let files = with_files(&e, "local_only").await;
    for (id, field, _) in SIX {
        heard.lock().unwrap().clear();
        let (engine, body) = (e.clone(), asked(&files, id, field));
        let running = tokio::spawn(async move { run(&engine, id, body).await });
        for _ in 0..200 {
            if !heard.lock().unwrap().is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(!heard.lock().unwrap().is_empty(), "{id} asked no model");
        running.abort();
        assert!(running.await.unwrap_err().is_cancelled(), "{id}");
        tokio::time::sleep(WRITING * 2).await;
        assert_eq!(saved(&e, &files).await, 0, "{id}");
    }
    let (status, made) = run(&e, "write-report", asked(&files, "write-report", "topic")).await;
    assert_eq!(status, StatusCode::CREATED, "{made}");
    assert_eq!(saved(&e, &files).await, 1);
}

#[tokio::test]
async fn a_chosen_file_that_is_gone_is_not_named_by_its_id() {
    let dir = tempfile::tempdir().unwrap();
    let (provider, _) = fake(Model::Good).await;
    let e = engine(dir.path(), vec![provider]);
    let files = with_files(&e, "local_only").await;
    let gone = json!({"project_id": files.project, "fields": {"aspect": WISH},
        "document_ids": [files.documents[0], "gone-id"]});
    let (status, problem) = run(&e, "compare-files", gone).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let detail = problem["detail"].as_str().unwrap();
    assert!(detail.contains("Choose the files again"), "{detail}");
    assert!(!detail.contains("gone-id"), "{detail}");
}

#[tokio::test]
async fn one_wrong_reply_is_asked_for_again() {
    let dir = tempfile::tempdir().unwrap();
    let (provider, heard) = fake(Model::Slip).await;
    let e = engine(dir.path(), vec![provider]);
    let files = with_files(&e, "local_only").await;
    let (_, made) = run(
        &e,
        "compare-files",
        asked(&files, "compare-files", "aspect"),
    )
    .await;
    assert_eq!(made["output"]["kind"], "table", "{made}");
    let heard = heard.lock().unwrap();
    assert_eq!(heard.len(), 2);
    let second = heard[1]["messages"][1]["content"].as_str().unwrap();
    assert!(second.contains("it was not a table"), "{second}");
}

#[tokio::test]
async fn a_starter_needs_its_fields_and_files() {
    let dir = tempfile::tempdir().unwrap();
    let (provider, heard) = fake(Model::Good).await;
    let e = engine(dir.path(), vec![provider]);
    let files = with_files(&e, "local_only").await;
    let one = &files.documents[0];
    let fields = |name: &str, value: &str| json!({name: value});
    for (id, body, expected) in [
        ("none", json!({}), 404),
        ("write-report", json!({}), 400),
        ("write-report", json!({"fields": fields("topic", " ")}), 400),
        (
            "write-report",
            json!({"fields": fields("topic", &"x".repeat(4001))}),
            400,
        ),
        (
            "write-report",
            json!({"fields": {"topic": "a", "other": "b"}}),
            400,
        ),
        (
            "write-report",
            json!({"project_id": "none", "fields": fields("topic", "a")}),
            404,
        ),
        (
            "research-topic",
            json!({"project_id": files.project, "fields": fields("topic", "a")}),
            400,
        ),
        (
            "compare-files",
            json!({"project_id": files.project, "fields": fields("aspect", "a"), "document_ids": [one, one]}),
            400,
        ),
        (
            "compare-files",
            json!({"fields": fields("aspect", "a"), "document_ids": files.documents}),
            404,
        ),
        (
            "ask-documents",
            json!({"fields": fields("question", "a")}),
            400,
        ),
    ] {
        let (status, problem) = run(&e, id, body.clone()).await;
        assert_eq!(status.as_u16(), expected, "{id} {body} {problem}");
    }
    assert!(heard.lock().unwrap().is_empty());
}

#[tokio::test]
async fn no_model_reads_files_that_it_may_not_read() {
    let dir = tempfile::tempdir().unwrap();
    let (local, heard) = fake(Model::Good).await;
    let remote = ProviderConfig {
        local: Some(false),
        ..local
    };
    let e = engine(dir.path(), vec![remote]);
    let files = with_files(&e, "local_only").await;
    let open = json!({"llm_policy": "remote_allowed"});
    let project = format!("/v1/projects/{}", files.project);
    call(&e, None, "PATCH", &project, Some(open.clone())).await;
    for (id, field, _) in &SIX[1..] {
        let (status, made) = run(&e, id, asked(&files, id, field)).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{id} {made}");
    }
    assert!(heard.lock().unwrap().is_empty());

    let collection = format!("/v1/collections/{}", files.collection);
    call(&e, None, "PATCH", &collection, Some(open)).await;
    let (status, made) = run(&e, "write-report", asked(&files, "write-report", "topic")).await;
    assert_eq!(status, StatusCode::CREATED, "{made}");
    let sent = heard.lock().unwrap().len();
    call(
        &e,
        None,
        "PATCH",
        &project,
        Some(json!({"llm_policy": "local_only"})),
    )
    .await;
    for (id, field, _) in SIX {
        let (status, made) = run(&e, id, asked(&files, id, field)).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{id} {made}");
    }
    assert_eq!(heard.lock().unwrap().len(), sent);
}

#[tokio::test]
async fn a_starter_without_a_model_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let e = engine(dir.path(), Vec::new());
    let (status, problem) = run(&e, "write-report", json!({"fields": {"topic": "a"}})).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(problem["type"], "/problems/no-model-connected");
}

#[tokio::test]
async fn a_change_by_the_model_is_a_new_version_beside_the_text_of_the_user() {
    let dir = tempfile::tempdir().unwrap();
    let (provider, heard) = fake(Model::Good).await;
    let e = engine(dir.path(), vec![provider]);
    let files = with_files(&e, "local_only").await;
    let (_, made) = run(&e, "write-report", asked(&files, "write-report", "topic")).await;
    let uri = format!("/v1/outputs/{}", made["output"]["id"].as_str().unwrap());
    let first = made["version"]["id"].clone();
    let mine = json!({"after": first, "content": "My own words"});
    let (_, mine) = call(&e, None, "POST", &format!("{uri}/versions"), Some(mine)).await;
    let mine = mine["version"]["id"].as_str().unwrap();

    let revise = format!("{uri}/revise");
    let asked_before = heard.lock().unwrap().len();
    let late = json!({"after": first, "request": "shorter"});
    let (status, _) = call(&e, None, "POST", &revise, Some(late)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let blank = json!({"after": mine, "request": " "});
    let (status, _) = call(&e, None, "POST", &revise, Some(blank)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(heard.lock().unwrap().len(), asked_before);

    let change = json!({"after": mine, "request": "shorter"});
    let (status, changed) = call(&e, None, "POST", &revise, Some(change)).await;
    assert_eq!(status, StatusCode::CREATED, "{changed}");
    assert_eq!(changed["version"]["made_by"], "model");
    assert_eq!(changed["version"]["number"], 3);
    let new = changed["version"]["id"].as_str().unwrap();
    let (_, both) = call(
        &e,
        None,
        "GET",
        &format!("{uri}/compare?from={mine}&to={new}"),
        None,
    )
    .await;
    assert_eq!(
        both["lines"],
        json!([{"change": "removed", "text": "My own words"}, {"change": "added", "text": "Changed text [S1]"}])
    );
    let strict = json!({"llm_policy": "no_llm"});
    let collection = format!("/v1/collections/{}", files.collection);
    call(&e, None, "PATCH", &collection, Some(strict)).await;
    let change = json!({"after": new, "request": "shorter"});
    let (status, _) = call(&e, None, "POST", &revise, Some(change)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a_changed_answer_is_no_longer_checked() {
    let dir = tempfile::tempdir().unwrap();
    let (provider, _) = fake(Model::Good).await;
    let e = engine(dir.path(), vec![provider]);
    let files = with_files(&e, "local_only").await;
    let wish = asked(&files, "ask-documents", "question");
    let (_, made) = run(&e, "ask-documents", wish).await;
    assert_eq!(made["version"]["checked"], "checked", "{made}");
    let uri = format!("/v1/outputs/{}", made["output"]["id"].as_str().unwrap());
    let first = made["version"]["id"].as_str().unwrap();

    let change = json!({"after": first, "request": "shorter"});
    let (status, changed) = call(&e, None, "POST", &format!("{uri}/revise"), Some(change)).await;
    assert_eq!(status, StatusCode::CREATED, "{changed}");
    let mine = json!({"after": changed["version"]["id"], "content": "My own words"});
    let (status, _) = call(&e, None, "POST", &format!("{uri}/versions"), Some(mine)).await;
    assert_eq!(status, StatusCode::CREATED);
    let restore = format!("{uri}/versions/{first}/restore");
    call(&e, None, "POST", &restore, None).await;

    let (_, versions) = call(&e, None, "GET", &format!("{uri}/versions"), None).await;
    let versions = versions.as_array().unwrap();
    let states: Vec<&str> = versions
        .iter()
        .map(|v| v["checked"].as_str().unwrap())
        .collect();
    assert_eq!(states, ["checked", "not_checked", "not_checked", "checked"]);
    assert!(versions.iter().all(|v| v["llm_policy"] == "local_only"));
}

#[tokio::test]
async fn a_text_keeps_the_rule_of_the_files_it_was_made_from() {
    let dir = tempfile::tempdir().unwrap();
    let (local, _) = fake(Model::Good).await;
    let (files, made) = {
        let e = engine(dir.path(), vec![local]);
        let files = with_files(&e, "local_only").await;
        let wish = asked(&files, "write-report", "topic");
        let (status, made) = run(&e, "write-report", wish).await;
        assert_eq!(status, StatusCode::CREATED, "{made}");
        (files, made)
    };
    let (online, heard) = fake(Model::Good).await;
    let online = ProviderConfig {
        local: Some(false),
        ..online
    };
    let e = engine(dir.path(), vec![online]);
    let project = format!("/v1/projects/{}", files.project);
    let link = format!("{project}/collections/{}", files.collection);
    let (status, _) = call(&e, None, "DELETE", &link, None).await;
    assert!(status.is_success(), "{status}");
    let open = json!({"llm_policy": "remote_allowed"});
    let (status, _) = call(&e, None, "PATCH", &project, Some(open)).await;
    assert_eq!(status, StatusCode::OK);

    let uri = format!("/v1/outputs/{}", made["output"]["id"].as_str().unwrap());
    let mine = json!({"after": made["version"]["id"], "content": "The rent is 900 euros."});
    let (_, mine) = call(&e, None, "POST", &format!("{uri}/versions"), Some(mine)).await;
    let change = json!({"after": mine["version"]["id"], "request": "shorter"});
    let (status, problem) = call(&e, None, "POST", &format!("{uri}/revise"), Some(change)).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{problem}");
    let detail = problem["detail"].as_str().unwrap();
    assert!(
        detail.contains("the files this text was made from"),
        "{detail}"
    );
    assert!(heard.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_broken_change_keeps_the_text() {
    let dir = tempfile::tempdir().unwrap();
    let (good, _) = fake(Model::Good).await;
    let files = {
        let e = engine(dir.path(), vec![good]);
        let files = with_files(&e, "local_only").await;
        let (status, _) = run(&e, "plan-project", asked(&files, "plan-project", "goal")).await;
        assert_eq!(status, StatusCode::CREATED);
        files
    };
    let (broken, _) = fake(Model::Broken).await;
    let e = engine(dir.path(), vec![broken]);
    let list = format!("/v1/outputs?project_id={}", files.project);
    let (_, plan) = call(&e, None, "GET", &list, None).await;
    let uri = format!("/v1/outputs/{}", plan[0]["id"].as_str().unwrap());
    let change = json!({"after": plan[0]["current_version_id"], "request": "shorter"});
    let (status, problem) = call(&e, None, "POST", &format!("{uri}/revise"), Some(change)).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY, "{problem}");
    let (_, versions) = call(&e, None, "GET", &format!("{uri}/versions"), None).await;
    assert_eq!(versions.as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn another_key_cannot_run_or_change_anything_of_a_project() {
    let dir = tempfile::tempdir().unwrap();
    let (provider, heard) = fake(Model::Good).await;
    let e = engine(dir.path(), vec![provider]);
    let files = with_files(&e, "local_only").await;
    let (_, made) = run(&e, "plan-project", asked(&files, "plan-project", "goal")).await;
    let sent = heard.lock().unwrap().len();
    let bob = key(&e, "bob", &["team"], Role::Admin);
    let reader = key(&e, "reader", &["*"], Role::Reader);
    let revise = format!(
        "/v1/outputs/{}/revise",
        made["output"]["id"].as_str().unwrap()
    );
    let change = json!({"after": made["version"]["id"], "request": "shorter"});
    for (key, expected) in [
        (&bob, StatusCode::NOT_FOUND),
        (&reader, StatusCode::FORBIDDEN),
    ] {
        let key = Some(key.as_str());
        for (id, field, _) in SIX {
            let uri = format!("/v1/starters/{id}/run");
            let (status, _) = call(&e, key, "POST", &uri, Some(asked(&files, id, field))).await;
            assert_eq!(status, expected, "{id}");
        }
        let (status, _) = call(&e, key, "POST", &revise, Some(change.clone())).await;
        assert_eq!(status, expected);
    }
    assert_eq!(heard.lock().unwrap().len(), sent);
}

#[test]
fn a_wrong_definition_is_refused_and_names_its_file() {
    let shipped =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../configs/starters/write-report.yaml");
    let shipped = std::fs::read_to_string(shipped).unwrap();
    for (from, to, why) in [
        ("id: write-report", "id: other", "not the name of the file"),
        ("way: write", "way: guess", "unknown variant"),
        ("order: 4", "order: 4\nextra: 1", "unknown field"),
        ("name: reader", "name: topic", "there twice"),
        ("{topic}", "{reader}", "no required field"),
        ("    required: true\n", "", "no field is required"),
        ("max_tokens: 2500", "max_tokens: 1", "max_tokens"),
        ("way: write", "way: answer", "an answer needs files"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("starters")).unwrap();
        assert!(shipped.contains(from), "{from}");
        let changed = shipped.replace(from, to);
        std::fs::write(dir.path().join("starters/write-report.yaml"), changed).unwrap();
        let error = load_starters(dir.path()).unwrap_err().to_string();
        assert!(
            error.contains("write-report.yaml") && error.contains(why),
            "{error}"
        );
    }
}
