use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use futures::future::BoxFuture;
use futures::{FutureExt, StreamExt};
use lumen_actions::{Action, Class, ProjectId, ProjectPath, Target, Task, Tool};
use lumen_core::config::PipelineConfig;
use lumen_core::{Error, Result};
use lumen_llm::{
    ChatRequest, Content, Message, Part, ToolCall, Tools, Turn, TurnEvent, TurnStream,
};
use lumen_server::agent::tools::{ReadProjectFile, Writer};
use lumen_server::agent::{AgentTool, Event, Job, Kit, Limits, Model, Stop};
use lumen_server::api::guard::StartSecret;
use lumen_server::{Engine, ServerConfig};
use lumen_store::{LOCAL_WORKSPACE, NewProject, ProjectChange, ProjectStatus, Role};
use serde_json::{Value, json};
use tokio::sync::mpsc;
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

struct Script(Mutex<Vec<Turn>>);

impl Model for Script {
    fn turn<'a>(&'a self, _: ChatRequest, _: &'a Tools) -> BoxFuture<'a, Result<TurnStream>> {
        let turn = self.0.lock().unwrap().remove(0);
        let text = turn.message.content.text().into_owned();
        let events = [Ok(TurnEvent::Text(text)), Ok(TurnEvent::Done(turn))];
        async move { Ok(futures::stream::iter(events).boxed()) }.boxed()
    }
}

fn assistant(content: Content) -> Message {
    Message {
        role: "assistant".into(),
        content,
    }
}

fn says(text: &str) -> Turn {
    Turn {
        message: assistant(Content::Text(text.into())),
        usage: Default::default(),
    }
}

fn writes(path: &str, text: &str) -> Turn {
    let call = ToolCall {
        id: "call-1".into(),
        name: "write_project_file".into(),
        arguments: json!({"path": path, "text": text}).to_string(),
        seal: None,
    };
    Turn {
        message: assistant(Content::Parts(vec![Part::ToolCall(call)])),
        usage: Default::default(),
    }
}

struct Run {
    engine: Arc<Engine>,
    admin: String,
    action: String,
    project: String,
    listing: String,
    ended: tokio::task::JoinHandle<()>,
    file: std::path::PathBuf,
    _dirs: (tempfile::TempDir, tempfile::TempDir),
}

async fn asked() -> Run {
    asked_by_key(true).await
}

async fn asked_by_key(with_key: bool) -> Run {
    let data = tempfile::tempdir().unwrap();
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("note.txt");
    std::fs::write(&file, "old").unwrap();
    let engine = engine(data.path());
    let mut admin = String::new();
    let mut asked_by = String::from("owner");
    if with_key {
        admin = key(&engine, "admin", &["*"], Role::Admin);
        asked_by = format!("key:{}", engine.store.api_keys().unwrap()[0].id);
    }
    let writer = Writer {
        folder: engine.project_folder(folder.path()).unwrap(),
        changes: Arc::clone(&engine.changes),
    };
    let new = NewProject {
        name: "Notes".into(),
        ..NewProject::default()
    };
    let project = engine
        .store
        .create_project(LOCAL_WORKSPACE, &new, "owner")
        .unwrap()
        .id;
    let (events, mut received) = mpsc::unbounded_channel();
    let job = Job {
        task: Task::new(ProjectId::new(&project), "t"),
        asked_by,
        messages: vec![Message::user("change the note")],
        messages_hold_outside_text: false,
        kit: Kit::new(writer.tools()).unwrap(),
        limits: Limits {
            steps: 20,
            time: Duration::from_secs(60),
            tokens: 1_000_000,
            spend: None,
        },
        max_tokens: 1000,
        temperature: 0.0,
        stop: Stop::default(),
        events,
    };
    let script = Script(Mutex::new(vec![writes("note.txt", "new"), says("done")]));
    let agent = Arc::clone(&engine.agent);
    let ended = tokio::spawn(async move {
        agent.run(&script, job).await.unwrap();
    });
    let action = loop {
        match received.recv().await.expect("the agent asks") {
            Event::Asked(pending) => break pending.record.id,
            _ => continue,
        }
    };
    Run {
        engine,
        admin,
        action,
        listing: format!("/v1/actions?project_id={project}"),
        project,
        ended,
        file,
        _dirs: (data, folder),
    }
}

#[tokio::test]
async fn a_question_is_shown_answered_once_and_undone() {
    let run = asked().await;
    let (engine, admin, id) = (&run.engine, run.admin.as_str(), run.action.as_str());

    let (status, listed) = call(engine, admin, "GET", &run.listing, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed[0]["id"], id);
    assert_eq!(listed[0]["state"], "waiting");
    assert_eq!(listed[0]["target"], "project file note.txt");
    assert_eq!(listed[0]["question"]["before"], "old");
    assert_eq!(listed[0]["question"]["after"], "new");
    assert_eq!(listed[0]["question"]["answers"], json!(["no", "once"]));
    assert_eq!(listed[0]["question"]["expired"], false);

    let answer = format!("/v1/actions/{id}/answer");
    let yes = Some(json!({"answer": "once"}));
    let (status, _) = call(engine, admin, "POST", &answer, yes.clone()).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = call(engine, admin, "POST", &answer, yes).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    run.ended.await.unwrap();
    assert_eq!(std::fs::read_to_string(&run.file).unwrap(), "new");

    let (_, listed) = call(engine, admin, "GET", &run.listing, None).await;
    assert_eq!(listed[0]["state"], "done");
    assert_eq!(listed[0]["can_undo"], true);
    assert_eq!(listed[0]["question"], Value::Null);

    std::fs::write(&run.file, "mine").unwrap();
    let undo = format!("/v1/actions/{id}/undo");
    let (status, told) = call(engine, admin, "POST", &undo, Some(json!({}))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(told["outcome"], "changed_since");
    assert_eq!(told["now"], json!({"kind": "text", "text": "mine"}));
    assert_eq!(std::fs::read_to_string(&run.file).unwrap(), "mine");

    std::fs::write(&run.file, [b'a', 0xff]).unwrap();
    let (_, told) = call(engine, admin, "POST", &undo, Some(json!({}))).await;
    assert_eq!(told["now"]["kind"], "bytes");
    assert_eq!(told["now"]["size"], 2);
    assert_eq!(told["saved"], json!({"kind": "text", "text": "old"}));

    let seen = Some(json!({"seen": told["state"]}));
    let (status, told) = call(engine, admin, "POST", &undo, seen).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(told["outcome"], "ended");
    assert_eq!(told["action"]["state"], "done");
    assert_eq!(std::fs::read_to_string(&run.file).unwrap(), "old");
}

#[tokio::test]
async fn another_key_neither_sees_nor_answers_an_action() {
    let run = asked().await;
    let (engine, id) = (&run.engine, run.action.as_str());
    let other = key(engine, "other", &["else"], Role::Admin);
    let viewer = key(engine, "viewer", &["*"], Role::Reader);
    let answer = format!("/v1/actions/{id}/answer");
    let undo = format!("/v1/actions/{id}/undo");
    let yes = Some(json!({"answer": "once"}));

    let (status, _) = call(engine, &other, "GET", &run.listing, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    for (uri, body) in [(&answer, yes.clone()), (&undo, Some(json!({})))] {
        let (status, _) = call(engine, &other, "POST", uri, body.clone()).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let (status, _) = call(engine, &viewer, "POST", uri, body).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }
    assert!(engine.agent.question(id).is_some());
    run.ended.abort();
}

#[tokio::test]
async fn a_late_yes_for_an_archived_project_is_a_conflict() {
    let run = asked().await;
    let (engine, admin, id) = (&run.engine, run.admin.as_str(), run.action.as_str());
    let archive = ProjectChange {
        status: Some(ProjectStatus::Archived),
        ..ProjectChange::default()
    };
    engine
        .store
        .update_project(LOCAL_WORKSPACE, &run.project, &archive)
        .unwrap();
    let answer = format!("/v1/actions/{id}/answer");
    let yes = Some(json!({"answer": "once"}));
    let (status, _) = call(engine, admin, "POST", &answer, yes).await;
    assert_eq!(status, StatusCode::CONFLICT);
    run.ended.await.unwrap();
    assert_eq!(std::fs::read_to_string(&run.file).unwrap(), "old");
    let (_, listed) = call(engine, admin, "GET", &run.listing, None).await;
    assert_eq!(listed[0]["state"], "refused");
}

#[tokio::test]
async fn an_open_question_is_listed_however_many_actions_follow_it() {
    let run = asked().await;
    let (engine, admin, id) = (&run.engine, run.admin.as_str(), run.action.as_str());
    let task = Task::new(ProjectId::new(&run.project), "later");
    let action = Action::new(
        Tool::classified("write_note", Class::Undoable),
        Target::Project(ProjectPath::new("a.md").unwrap()),
        "x",
    );
    for _ in 0..101 {
        engine
            .store
            .add_action(LOCAL_WORKSPACE, &task, &action, false, "owner", None)
            .unwrap();
    }
    let (_, listed) = call(engine, admin, "GET", &run.listing, None).await;
    assert_eq!(listed.as_array().unwrap().len(), 101);
    assert_eq!(listed[0]["id"], id);
    assert_eq!(listed[0]["state"], "waiting");
    run.ended.abort();
}

#[tokio::test]
async fn a_caller_without_proof_can_refuse_but_not_allow() {
    let run = asked_by_key(false).await;
    let (engine, id) = (&run.engine, run.action.as_str());
    let answer = format!("/v1/actions/{id}/answer");
    let undo = format!("/v1/actions/{id}/undo");
    let yes = json!({"answer": "once"});
    let new_key = json!({"name": "mine"});

    let (status, listed) = call(engine, "", "GET", &run.listing, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed[0]["id"], id);
    for (uri, body) in [
        (answer.as_str(), yes.clone()),
        (undo.as_str(), json!({})),
        ("/v1/keys", new_key),
    ] {
        let (status, told) = call(engine, "", "POST", uri, Some(body)).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{uri} {told}");
    }
    assert!(engine.store.api_keys().unwrap().is_empty());
    assert!(engine.agent.question(id).is_some());

    let no = Some(json!({"answer": "no"}));
    let (status, _) = call(engine, "", "POST", &answer, no).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    run.ended.await.unwrap();
    assert_eq!(std::fs::read_to_string(&run.file).unwrap(), "old");
}

#[tokio::test]
async fn the_start_secret_proves_a_caller() {
    const SECRET: &str = "0123456789abcdef0123456789abcdef";
    let run = asked_by_key(false).await;
    let (engine, id) = (&run.engine, run.action.as_str());
    engine
        .start_secret
        .get_or_init(|| StartSecret::new(SECRET).unwrap());
    let answer = format!("/v1/actions/{id}/answer");
    let yes = Some(json!({"answer": "once"}));
    let (status, _) = call(engine, SECRET, "POST", &answer, yes).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    run.ended.await.unwrap();
    assert_eq!(std::fs::read_to_string(&run.file).unwrap(), "new");
    let undo = format!("/v1/actions/{id}/undo");
    let (status, told) = call(engine, SECRET, "POST", &undo, Some(json!({}))).await;
    assert_eq!(status, StatusCode::OK, "{told}");
    let new_key = Some(json!({"name": "mine"}));
    let (status, _) = call(engine, SECRET, "POST", "/v1/keys", new_key).await;
    assert_eq!(status, StatusCode::CREATED);
}

#[tokio::test]
async fn the_file_tools_cannot_reach_the_folders_of_lumen() {
    let around = tempfile::tempdir().unwrap();
    let data = around.path().join("data");
    let engine = engine(&data);
    assert!(matches!(
        engine.project_folder(&data),
        Err(Error::Forbidden(_))
    ));
    let folder = engine.project_folder(around.path()).unwrap();
    let read = ReadProjectFile(folder.clone());
    let refused = read
        .propose(json!({"path": "data/lumen.db"}))
        .err()
        .unwrap();
    assert!(refused.contains("belongs to Lumen"), "{refused}");
    let writer = Writer {
        folder,
        changes: Arc::clone(&engine.changes),
    };
    let write = writer
        .tools()
        .into_iter()
        .find(|tool| tool.tool().name() == "write_project_file")
        .unwrap();
    let input = json!({"path": "data/planted.json", "text": "{}"});
    assert!(write.propose(input).is_err());
}
