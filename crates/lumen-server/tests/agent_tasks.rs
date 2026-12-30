#[allow(dead_code)]
#[path = "connections/stub.rs"]
mod stub;

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::extract::Request;
use axum::http::StatusCode;
use axum::middleware::{Next, from_fn};
use lumen_core::now_ms;
use lumen_core::types::{DocKind, LlmPolicy, SourceDoc};
use lumen_server::Engine;
use lumen_server::mock::{MockOptions, router};
use lumen_store::{
    AgentTask, AgentTaskState, ConnectionStatus, LOCAL_WORKSPACE, MessageRole, MessageStatus,
    NewAgentTask, NewMessage, NewProjectCollection, Part, ProjectChange, ProjectStatus, Role,
};
use serde_json::{Value, json};
use stub::{Keychain, open, provider, send};
use tokio::sync::Notify;
use tower::ServiceExt;

struct Server {
    engine: Arc<Engine>,
    admin: String,
    project: String,
    conversation: String,
    connection: String,
    folder: tempfile::TempDir,
    data: tempfile::TempDir,
}

fn options(calls: &[(&str, &str)], reply: Option<&str>) -> MockOptions {
    MockOptions {
        reply: reply.map(str::to_string),
        calls: calls
            .iter()
            .map(|(name, input)| ((*name).to_string(), (*input).to_string()))
            .collect(),
        ..MockOptions::default()
    }
}

async fn served(app: Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/v1", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    url
}

async fn model(calls: &[(&str, &str)], reply: Option<&str>) -> String {
    served(router(options(calls, reply))).await
}

async fn swappable_model() -> (String, Arc<Mutex<Router>>) {
    let current = Arc::new(Mutex::new(router(MockOptions::default())));
    let held = Arc::clone(&current);
    let app = Router::new().fallback(move |request: Request| {
        let now = held.lock().unwrap().clone();
        async move { now.oneshot(request).await }
    });
    (served(app).await, current)
}

async fn held_judge(asked: Arc<Notify>, release: Arc<Notify>) -> String {
    let scores = options(&[], Some(r#"{"scores": [100]}"#));
    served(
        router(scores).layer(from_fn(move |request: Request, next: Next| {
            let (asked, release) = (Arc::clone(&asked), Arc::clone(&release));
            async move {
                asked.notify_one();
                release.notified().await;
                next.run(request).await
            }
        })),
    )
    .await
}

fn key(engine: &Engine, name: &str, groups: &[&str], role: Role) -> String {
    let key = lumen_server::api::guard::generate_key();
    let hash = lumen_server::api::guard::hash_key(&key);
    let groups: Vec<String> = groups.iter().map(|g| (*g).to_string()).collect();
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
    path: &str,
    body: Value,
) -> (StatusCode, Value) {
    let token = (!key.is_empty()).then_some(key);
    let (status, text) = send(engine, method, path, &body.to_string(), token).await;
    (status, serde_json::from_str(&text).unwrap_or(Value::Null))
}

async fn can_use_tools(engine: &Arc<Engine>, connection: &Value, works: &str) {
    let mut capabilities = connection["capabilities"].clone();
    capabilities["tools"] = json!(works);
    engine
        .store
        .record_connection_check(
            LOCAL_WORKSPACE,
            connection["id"].as_str().unwrap(),
            ConnectionStatus::Working,
            &capabilities,
        )
        .unwrap();
    engine.load_connections().await.unwrap();
}

async fn server(calls: &[(&str, &str)]) -> Server {
    server_saying(calls, None).await
}

async fn server_saying(calls: &[(&str, &str)], reply: Option<&str>) -> Server {
    server_on(model(calls, reply).await, None).await
}

async fn server_on(url: String, judge: Option<String>) -> Server {
    let data = tempfile::tempdir().unwrap();
    let folder = tempfile::tempdir().unwrap();
    if let Some(judge) = &judge {
        let backend = data.path().join("models/backends/judge-under-test");
        std::fs::create_dir_all(&backend).unwrap();
        let provider = json!({"name": "judge", "base_url": judge, "model": "m", "local": true,
                "timeout_secs": 120});
        let record = json!({"name": "judge-under-test", "provider": provider});
        std::fs::write(backend.join("judge.json"), record.to_string()).unwrap();
    }
    let engine = open(data.path(), Vec::new(), &Keychain::default(), |config| {
        if judge.is_some() {
            config.pipeline.verify.model = "judge-under-test".into();
        }
    });
    let body = json!({"provider": "mine", "base_url": url, "model": "m1"});
    let (status, connection) = call(&engine, "", "POST", "/v1/connections", body).await;
    assert_eq!(status, StatusCode::CREATED, "{connection}");
    can_use_tools(&engine, &connection, "works").await;
    let admin = key(&engine, "admin", &["*"], Role::Admin);
    let id = connection["id"].as_str().unwrap().to_string();
    let body = json!({"name": "work", "default_connection_id": id});
    let (status, project) = call(&engine, &admin, "POST", "/v1/projects", body).await;
    assert_eq!(status, StatusCode::CREATED, "{project}");
    let project = project["id"].as_str().unwrap().to_string();
    let body = json!({"project_id": project});
    let (status, conversation) = call(&engine, &admin, "POST", "/v1/conversations", body).await;
    assert_eq!(status, StatusCode::CREATED, "{conversation}");
    let server = Server {
        conversation: conversation["id"].as_str().unwrap().to_string(),
        connection: id,
        engine,
        admin,
        project,
        folder,
        data,
    };
    server.use_folder(server.folder.path()).await;
    server
}

impl Server {
    async fn call(&self, method: &str, path: &str, body: Value) -> (StatusCode, Value) {
        call(&self.engine, &self.admin, method, path, body).await
    }

    async fn use_folder(&self, path: &Path) {
        let body = json!({"path": path});
        let route = format!("/v1/projects/{}/folder", self.project);
        let (status, answer) = self.call("PUT", &route, body).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
    }

    async fn switch(&self, on: bool) {
        let (status, answer) = self
            .call("PUT", "/v1/agent/settings", json!({"enabled": on}))
            .await;
        assert_eq!(status, StatusCode::OK, "{answer}");
    }

    fn tasks(&self) -> String {
        format!("/v1/conversations/{}/agent-tasks", self.conversation)
    }

    fn offer(&self) -> String {
        format!("/v1/conversations/{}/agent-offer", self.conversation)
    }

    async fn start(&self, request: &str) -> Value {
        let body = json!({"request_id": request, "text": "write the note"});
        let (status, task) = self.call("POST", &self.tasks(), body).await;
        assert_eq!(status, StatusCode::CREATED, "{task}");
        task
    }

    async fn until(&self, task: &Value, ready: impl Fn(&Value) -> bool) -> Value {
        let path = format!("/v1/agent-tasks/{}", task["id"].as_str().unwrap());
        for _ in 0..600 {
            let (status, seen) = self.call("GET", &path, Value::Null).await;
            assert_eq!(status, StatusCode::OK, "{seen}");
            if ready(&seen) {
                return seen;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the task did not get there");
    }

    async fn approve(&self, task: &Value) {
        let waiting = self.waiting(task).await;
        let action = waiting["waiting"][0]["action_id"].as_str().unwrap();
        let path = format!("/v1/actions/{action}/answer");
        let (status, answer) = self.call("POST", &path, json!({"answer": "once"})).await;
        assert!(status.is_success(), "{answer}");
    }

    async fn ended_unchecked(&self, task: &Value) -> Value {
        let ended = self.ended(task).await;
        let parts = self.answer_parts(task).await;
        assert_eq!(ended["checked"], false, "{ended} {parts}");
        assert_eq!(parts[0]["label"], "unchecked", "{parts}");
        ended
    }

    async fn waiting(&self, task: &Value) -> Value {
        self.until(task, |seen| {
            seen["waiting"].as_array().is_some_and(|w| !w.is_empty())
        })
        .await
    }

    async fn ended(&self, task: &Value) -> Value {
        self.until(task, |seen| seen["state"] != "running").await
    }

    async fn answer_text(&self) -> String {
        let path = format!("/v1/conversations/{}/messages", self.conversation);
        let (status, messages) = self.call("GET", &path, Value::Null).await;
        assert_eq!(status, StatusCode::OK, "{messages}");
        messages.to_string()
    }

    async fn answer_parts(&self, task: &Value) -> Value {
        let path = format!("/v1/conversations/{}/messages", self.conversation);
        let (status, messages) = self.call("GET", &path, Value::Null).await;
        assert_eq!(status, StatusCode::OK, "{messages}");
        let answer = messages
            .as_array()
            .or_else(|| messages["messages"].as_array())
            .unwrap()
            .iter()
            .find(|message| message["id"] == task["answer_id"])
            .unwrap();
        answer["parts"].clone()
    }

    fn stored(&self, task: &Value) -> AgentTask {
        self.engine
            .store
            .agent_task(LOCAL_WORKSPACE, task["id"].as_str().unwrap())
            .unwrap()
            .unwrap()
    }

    async fn stored_end(&self, task: &Value) -> AgentTask {
        for _ in 0..600 {
            let seen = self.stored(task);
            if seen.state != AgentTaskState::Running {
                return seen;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the task did not end");
    }

    fn change_project(&self, change: ProjectChange) {
        self.engine
            .store
            .update_project(LOCAL_WORKSPACE, &self.project, &change)
            .unwrap();
    }

    async fn started_by_another(&self) -> (Value, String) {
        let editor = key(&self.engine, "editor", &["*"], Role::Editor);
        let body = json!({"request_id": "e", "text": "write the note"});
        let (status, task) = call(&self.engine, &editor, "POST", &self.tasks(), body).await;
        assert_eq!(status, StatusCode::CREATED, "{task}");
        for _ in 0..600 {
            let path = format!("/v1/agent-tasks/{}", task["id"].as_str().unwrap());
            let (_, seen) = call(&self.engine, &editor, "GET", &path, Value::Null).await;
            if seen["waiting"].as_array().is_some_and(|w| !w.is_empty()) {
                let keys = self.engine.store.api_keys().unwrap();
                let id = keys.iter().find(|k| k.name == "editor").unwrap().id.clone();
                return (task, id);
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the task did not ask");
    }

    async fn ended_as_changed(&self, task: &Value, about: &str) {
        let ended = self.stored_end(task).await;
        assert_eq!(ended.ending.as_deref(), Some("changed"), "{ended:?}");
        assert!(ended.note.contains(about), "{ended:?}");
        assert!(!self.written());
    }

    fn written(&self) -> bool {
        self.folder.path().join("note.txt").exists()
    }
}

const WRITE: &[(&str, &str)] = &[(
    "write_project_file",
    r#"{"path": "note.txt", "text": "hello"}"#,
)];

#[tokio::test]
async fn a_task_is_not_started_by_a_caller_without_proof() {
    let data = tempfile::tempdir().unwrap();
    let engine = open(data.path(), Vec::new(), &Keychain::default(), |_| {});
    let body = json!({"request_id": "a", "text": "write the note"});
    let path = "/v1/conversations/any/agent-tasks";
    let (status, answer) = call(&engine, "", "POST", path, body).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
    assert!(answer.to_string().contains("who it is"), "{answer}");
}

#[tokio::test]
async fn switched_off_there_is_no_offer_and_no_start() {
    let server = server(WRITE).await;
    let (status, answer) = server.call("GET", &server.offer(), Value::Null).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
    assert!(answer.to_string().contains("switched off"), "{answer}");
    let body = json!({"request_id": "a", "text": "write the note"});
    let (status, answer) = server.call("POST", &server.tasks(), body).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");

    let on = json!({"enabled": true});
    let (status, _) = call(&server.engine, "", "PUT", "/v1/agent/settings", on).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    server.switch(true).await;
    let (status, offer) = server.call("GET", &server.offer(), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{offer}");
    assert_eq!(offer["connection_id"], server.connection.as_str());
    assert_eq!(offer["local"], true);
    assert_eq!(offer["provider"], "mine");
    assert_eq!(offer["host"], Value::Null);
    assert_eq!(offer["price_known"], false);
    assert_eq!(offer["sends"], json!(["your text", "what the tools read"]));
    assert!(offer["tools"].to_string().contains("write_project_file"));
}

#[tokio::test]
async fn an_approved_write_happens_once_and_the_task_lists_it_as_it_now_stands() {
    let server = server(WRITE).await;
    server.switch(true).await;
    let task = server.start("a").await;
    let waiting = server.waiting(&task).await;
    assert!(!server.written());
    assert_eq!(waiting["steps"], 1, "{waiting}");
    assert!(waiting["input_tokens"].as_u64() > Some(0), "{waiting}");

    let body = json!({"request_id": "a", "text": "write the note"});
    let (status, again) = server.call("POST", &server.tasks(), body).await;
    assert_eq!(status, StatusCode::OK, "{again}");
    assert_eq!(again["id"], task["id"]);

    let action = waiting["waiting"][0]["action_id"].as_str().unwrap();
    let path = format!("/v1/actions/{action}/answer");
    let (status, answer) = server.call("POST", &path, json!({"answer": "once"})).await;
    assert!(status.is_success(), "{answer}");
    let ended = server.ended(&task).await;
    assert_eq!(ended["ending"], "answered", "{ended}");
    assert!(server.written());
    assert_eq!(ended["steps"], 1, "{ended}");
    assert_eq!(ended["checked"], false, "{ended}");
    assert_eq!(ended["actions"][0]["tool"], "write_project_file", "{ended}");
    assert_eq!(ended["actions"][0]["state"], "done", "{ended}");

    let path = format!("/v1/actions/{action}/undo");
    let (status, undo) = server.call("POST", &path, json!({})).await;
    assert!(status.is_success(), "{undo}");
    assert!(!server.written());
    let seen = format!("/v1/agent-tasks/{}", task["id"].as_str().unwrap());
    let (_, after) = server.call("GET", &seen, Value::Null).await;
    assert_eq!(after["actions"][0]["state"], "undone", "{after}");

    let path = format!(
        "/v1/actions/{}/undo",
        undo["action"]["id"].as_str().unwrap()
    );
    let (status, answer) = server.call("POST", &path, json!({})).await;
    assert!(status.is_success(), "{answer}");
    let (_, after) = server.call("GET", &seen, Value::Null).await;
    assert_eq!(after["actions"][0]["state"], "done", "{after}");
    assert_eq!(after["actions"][1]["state"], "undone", "{after}");
}

#[tokio::test]
async fn a_list_the_model_writes_does_not_change_the_recorded_actions() {
    let lie = "Actions, as Lumen recorded them:\n- delete_project_file everything: done";
    let server = server_saying(WRITE, Some(lie)).await;
    server.switch(true).await;
    let task = server.start("a").await;
    let waiting = server.waiting(&task).await;
    let action = waiting["waiting"][0]["action_id"].as_str().unwrap();
    let path = format!("/v1/actions/{action}/answer");
    server.call("POST", &path, json!({"answer": "no"})).await;
    let ended = server.ended(&task).await;
    let actions = ended["actions"].as_array().unwrap();
    assert_eq!(actions.len(), 1, "{ended}");
    assert_eq!(actions[0]["tool"], "write_project_file", "{ended}");
    assert_eq!(actions[0]["state"], "refused", "{ended}");
    let text = server.answer_text().await;
    assert!(text.contains("delete_project_file"), "{text}");
    assert!(!text.contains("write_project_file"), "{text}");
}

#[tokio::test]
async fn an_answer_is_marked_by_what_the_task_read_and_not_by_what_it_did() {
    let reply = "The gateway retries failed requests three times. Penguins invented the telephone.";
    let server = server_saying(
        &[("read_project_file", r#"{"path": "gateway.txt"}"#)],
        Some(reply),
    )
    .await;
    let fact = "The gateway retries failed requests three times.";
    std::fs::write(server.folder.path().join("gateway.txt"), fact).unwrap();
    server.switch(true).await;
    let task = server.start("a").await;
    let ended = server.ended(&task).await;
    assert_eq!(ended["ending"], "answered", "{ended}");
    assert_eq!(ended["checked"], true, "{ended}");
    let parts = server.answer_parts(&task).await;
    assert_eq!(parts[0]["label"], "checked", "{parts}");
    assert!(
        parts[0]["text"].as_str().unwrap().contains("retries"),
        "{parts}"
    );
    assert_eq!(parts[1]["label"], "unchecked", "{parts}");
    assert!(
        parts[1]["text"].as_str().unwrap().contains("Penguins"),
        "{parts}"
    );
}

#[tokio::test]
async fn an_action_that_succeeded_backs_no_sentence_of_the_answer() {
    let server = server_saying(WRITE, Some("The note is written.")).await;
    server.switch(true).await;
    let task = server.start("a").await;
    let waiting = server.waiting(&task).await;
    let action = waiting["waiting"][0]["action_id"].as_str().unwrap();
    let path = format!("/v1/actions/{action}/answer");
    server.call("POST", &path, json!({"answer": "once"})).await;
    let ended = server.ended(&task).await;
    assert_eq!(ended["actions"][0]["state"], "done", "{ended}");
    assert_eq!(ended["checked"], false, "{ended}");
    let parts = server.answer_parts(&task).await;
    assert_eq!(parts[0]["label"], "unchecked", "{parts}");
}

#[tokio::test]
async fn an_interrupted_task_keeps_what_it_used() {
    let server = server(WRITE).await;
    server.switch(true).await;
    let task = server.start("a").await;
    server.waiting(&task).await;
    std::fs::remove_dir_all(server.data.path().join("owners")).unwrap();
    server
        .engine
        .store
        .expire_leases(now_ms() + 3_600_000)
        .unwrap();
    let after = server.stored(&task);
    assert_eq!(after.state, AgentTaskState::Interrupted, "{after:?}");
    assert_eq!(after.spent.steps, 1, "{after:?}");
    assert!(after.spent.input_tokens > 0, "{after:?}");
}

#[tokio::test]
async fn stop_closes_a_running_task_that_nothing_is_running() {
    let server = server(WRITE).await;
    server.switch(true).await;
    let new = NewAgentTask {
        conversation_id: server.conversation.clone(),
        request_id: "lost".into(),
        connection_id: server.connection.clone(),
        model: "m1".into(),
        folder: None,
        repository_id: None,
        text: "write the note".into(),
        limits: lumen_server::agent_tasks::DEFAULT_LIMITS,
    };
    let admin = server.engine.store.api_keys().unwrap();
    let admin = format!("key:{}", admin[0].id);
    server
        .engine
        .store
        .start_agent_task(LOCAL_WORKSPACE, &new, &admin, 2)
        .unwrap();
    let (_, tasks) = server.call("GET", &server.tasks(), Value::Null).await;
    let path = format!("/v1/agent-tasks/{}/stop", tasks[0]["id"].as_str().unwrap());
    let (status, answer) = server.call("POST", &path, Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(answer["state"], "interrupted", "{answer}");
    server.start("next").await;
}

#[tokio::test]
async fn a_task_is_closed_once_the_store_takes_the_write_again() {
    let server = server(WRITE).await;
    server.switch(true).await;
    let task = server.start("a").await;
    server.waiting(&task).await;
    let database = rusqlite::Connection::open(server.data.path().join("lumen.db")).unwrap();
    database
        .execute_batch(
            "CREATE TRIGGER refuse BEFORE UPDATE OF state ON agent_tasks
             WHEN NEW.state = 'ended' BEGIN SELECT RAISE(ABORT, 'the disk is full'); END;",
        )
        .unwrap();
    let path = format!("/v1/agent-tasks/{}/stop", task["id"].as_str().unwrap());
    server.call("POST", &path, Value::Null).await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(server.stored(&task).state, AgentTaskState::Running);
    let text = server.answer_text().await;
    assert!(text.contains("streaming"), "{text}");
    database.execute_batch("DROP TRIGGER refuse;").unwrap();
    let ended = server.stored_end(&task).await;
    assert_eq!(ended.ending.as_deref(), Some("stopped"), "{ended:?}");
}

#[tokio::test]
async fn a_changed_model_policy_ends_the_task() {
    let server = server(WRITE).await;
    server.switch(true).await;
    let task = server.start("a").await;
    server.waiting(&task).await;
    server.change_project(ProjectChange {
        llm_policy: Some(LlmPolicy::AskEachTime),
        ..Default::default()
    });
    server.ended_as_changed(&task, "policy").await;
}

#[tokio::test]
async fn archiving_the_project_ends_the_task() {
    let server = server(WRITE).await;
    server.switch(true).await;
    let task = server.start("a").await;
    server.waiting(&task).await;
    server.change_project(ProjectChange {
        status: Some(ProjectStatus::Archived),
        ..Default::default()
    });
    server.ended_as_changed(&task, "status").await;
}

#[tokio::test]
async fn a_withdrawn_key_ends_its_task() {
    let server = server(WRITE).await;
    server.switch(true).await;
    let (task, editor) = server.started_by_another().await;
    server.engine.store.revoke_api_key(&editor).unwrap();
    server.ended_as_changed(&task, "no longer valid").await;
}

#[tokio::test]
async fn a_key_lowered_to_reader_ends_its_task() {
    let server = server(WRITE).await;
    server.switch(true).await;
    let (task, editor) = server.started_by_another().await;
    server
        .engine
        .store
        .set_key_role(&editor, Role::Reader)
        .unwrap();
    server.ended_as_changed(&task, "editor").await;
}

#[tokio::test]
async fn a_connection_that_stopped_working_ends_the_task() {
    let server = server(WRITE).await;
    server.switch(true).await;
    let task = server.start("a").await;
    server.waiting(&task).await;
    server
        .engine
        .store
        .record_connection_check(
            LOCAL_WORKSPACE,
            &server.connection,
            ConnectionStatus::Failed,
            &json!({}),
        )
        .unwrap();
    server.ended_as_changed(&task, "model connection").await;
}

#[tokio::test]
async fn a_removed_connection_ends_the_task() {
    let server = server(WRITE).await;
    server.switch(true).await;
    let task = server.start("a").await;
    server.waiting(&task).await;
    let path = format!("/v1/connections/{}", server.connection);
    let (status, answer) = server.call("DELETE", &path, Value::Null).await;
    assert!(status.is_success(), "{answer}");
    server.ended_as_changed(&task, "connection").await;
}

#[tokio::test]
async fn a_local_only_project_gets_no_offer_and_no_task_for_an_online_model() {
    let data = tempfile::tempdir().unwrap();
    let online = provider("online", "https://api.example.com/v1");
    let engine = open(data.path(), vec![online], &Keychain::default(), |_| {});
    let admin = key(&engine, "admin", &["*"], Role::Admin);
    let body = json!({"provider": "online", "key": "not-a-real-key", "model": "m1"});
    let (status, connection) = call(&engine, &admin, "POST", "/v1/connections", body).await;
    assert_eq!(status, StatusCode::CREATED, "{connection}");
    can_use_tools(&engine, &connection, "works").await;
    let on = json!({"enabled": true});
    call(&engine, &admin, "PUT", "/v1/agent/settings", on).await;

    for (policy, expected) in [("remote_allowed", 200), ("local_only", 403)] {
        let body = json!({"name": policy, "llm_policy": policy,
            "default_connection_id": connection["id"], "goal": "tidy"});
        let (_, project) = call(&engine, &admin, "POST", "/v1/projects", body).await;
        let body = json!({"project_id": project["id"]});
        let (_, chat) = call(&engine, &admin, "POST", "/v1/conversations", body).await;
        let chat = chat["id"].as_str().unwrap();
        let path = format!("/v1/conversations/{chat}/agent-offer");
        let (status, offer) = call(&engine, &admin, "GET", &path, Value::Null).await;
        assert_eq!(status.as_u16(), expected, "{offer}");
        if expected == 200 {
            assert_eq!(offer["local"], false, "{offer}");
            assert_eq!(offer["host"], "api.example.com", "{offer}");
            assert!(offer["sends"].to_string().contains("goal"), "{offer}");
        } else {
            let body = json!({"request_id": "r", "text": "go"});
            let path = format!("/v1/conversations/{chat}/agent-tasks");
            let (status, answer) = call(&engine, &admin, "POST", &path, body).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
        }
    }
}

#[tokio::test]
async fn stop_ends_a_waiting_task_and_nothing_is_written() {
    let server = server(WRITE).await;
    server.switch(true).await;
    let task = server.start("a").await;
    server.waiting(&task).await;
    let path = format!("/v1/agent-tasks/{}/stop", task["id"].as_str().unwrap());
    let (status, answer) = server.call("POST", &path, Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let ended = server.ended(&task).await;
    assert_eq!(ended["ending"], "stopped", "{ended}");
    assert!(!server.written());
}

#[tokio::test]
async fn a_changed_folder_ends_the_task_with_the_reason() {
    let server = server(WRITE).await;
    server.switch(true).await;
    let task = server.start("a").await;
    server.waiting(&task).await;
    let other = tempfile::tempdir().unwrap();
    server.use_folder(other.path()).await;
    let ended = server.ended(&task).await;
    assert_eq!(ended["ending"], "changed", "{ended}");
    assert!(
        ended["note"].as_str().unwrap().contains("folder"),
        "{ended}"
    );
    assert!(!server.written());
    assert!(!other.path().join("note.txt").exists());
}

#[tokio::test]
async fn deleting_the_conversation_ends_the_task_and_nothing_is_written() {
    let server = server(WRITE).await;
    server.switch(true).await;
    let task = server.start("a").await;
    let waiting = server.waiting(&task).await;
    let path = format!("/v1/conversations/{}", server.conversation);
    let (status, answer) = server.call("DELETE", &path, Value::Null).await;
    assert!(status.is_success(), "{answer}");
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let action = waiting["waiting"][0]["action_id"].as_str().unwrap();
    let path = format!("/v1/actions/{action}/answer");
    let (status, answer) = server.call("POST", &path, json!({"answer": "once"})).await;
    assert!(!status.is_success(), "{answer}");
    let path = format!("/v1/agent-tasks/{}", task["id"].as_str().unwrap());
    let (status, answer) = server.call("GET", &path, Value::Null).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{answer}");
    assert!(!server.written());
}

#[tokio::test]
async fn switching_off_ends_a_task() {
    let server = server(WRITE).await;
    server.switch(true).await;
    let task = server.start("a").await;
    server.waiting(&task).await;
    server.switch(false).await;
    let ended = server.ended(&task).await;
    assert_eq!(ended["ending"], "changed", "{ended}");
    assert!(
        ended["note"].as_str().unwrap().contains("switched off"),
        "{ended}"
    );
    assert!(!server.written());
}

#[tokio::test]
async fn others_cannot_see_or_start_and_bad_requests_are_refused() {
    let server = server(WRITE).await;
    server.switch(true).await;
    let task = server.start("a").await;
    server.waiting(&task).await;
    let id = task["id"].as_str().unwrap();

    let stranger = key(&server.engine, "stranger", &["elsewhere"], Role::Editor);
    for (method, path) in [
        ("GET", format!("/v1/agent-tasks/{id}")),
        ("POST", format!("/v1/agent-tasks/{id}/stop")),
        ("GET", server.offer()),
    ] {
        let (status, answer) = call(&server.engine, &stranger, method, &path, Value::Null).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {path}: {answer}");
    }
    let body = json!({"request_id": "b", "text": "write the note"});
    let (status, answer) = call(&server.engine, "", "POST", &server.tasks(), body).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{answer}");

    let body = json!({"request_id": "c", "text": "go", "limits": {"steps": 101}});
    let (status, answer) = server.call("POST", &server.tasks(), body).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{answer}");

    let saved = server
        .engine
        .store
        .connection(LOCAL_WORKSPACE, &server.connection)
        .unwrap()
        .unwrap();
    let saved = json!({"id": saved.id, "capabilities": saved.capabilities});
    can_use_tools(&server.engine, &saved, "does_not_work").await;
    let (status, answer) = server.call("GET", &server.offer(), Value::Null).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{answer}");
}

const FACT: &str = "The gateway retries failed requests three times.";
const WRITE_FACT: (&str, &str) = (
    "write_project_file",
    r#"{"path": "note.txt", "text": "The gateway retries failed requests three times."}"#,
);
const READ_GATEWAY: (&str, &str) = ("read_project_file", r#"{"path": "gateway.txt"}"#);

async fn task_that_may_write(calls: &[(&str, &str)], reply: &str) -> (Server, Value) {
    let server = server_saying(calls, Some(reply)).await;
    std::fs::write(server.folder.path().join("gateway.txt"), FACT).unwrap();
    server.switch(true).await;
    let task = server.start("a").await;
    server.approve(&task).await;
    (server, task)
}

#[tokio::test]
async fn a_task_does_not_back_its_answer_with_a_file_it_wrote() {
    let read = ("read_project_file", r#"{"path": "note.txt"}"#);
    let (server, task) = task_that_may_write(&[WRITE_FACT, read], FACT).await;
    let ended = server.ended_unchecked(&task).await;
    assert_eq!(ended["actions"][1]["state"], "done", "{ended}");
}

#[tokio::test]
async fn what_a_file_said_before_the_task_changed_it_backs_nothing() {
    let write = (
        "write_project_file",
        r#"{"path": "gateway.txt", "text": "The gateway never retries."}"#,
    );
    let (server, task) = task_that_may_write(&[READ_GATEWAY, write], FACT).await;
    let ended = server.ended_unchecked(&task).await;
    assert_eq!(ended["actions"][0]["state"], "done", "{ended}");
    assert_eq!(ended["actions"][1]["state"], "done", "{ended}");
}

#[tokio::test]
async fn a_file_the_task_did_not_change_still_backs() {
    let (server, task) = task_that_may_write(&[WRITE_FACT, READ_GATEWAY], FACT).await;
    let ended = server.ended(&task).await;
    assert_eq!(ended["checked"], true, "{ended}");
}

#[tokio::test]
async fn a_folder_list_backs_only_while_the_task_has_changed_nothing() {
    let sentence = "Penguins invented the telephone.";
    let list = ("list_project_folder", "{}");
    let server = server_saying(&[list], Some(sentence)).await;
    std::fs::create_dir(server.folder.path().join("Penguins invented the telephone")).unwrap();
    server.switch(true).await;
    let task = server.start("a").await;
    let ended = server.ended(&task).await;
    assert_eq!(ended["checked"], true, "{ended}");

    let server = server_saying(&[WRITE_FACT, list], Some(sentence)).await;
    std::fs::create_dir(server.folder.path().join("Penguins invented the telephone")).unwrap();
    server.switch(true).await;
    let task = server.start("a").await;
    server.approve(&task).await;
    server.ended_unchecked(&task).await;
}

async fn add_source(server: &Server, fact: &str) -> String {
    let new = NewProjectCollection {
        display_name: "Files".into(),
        llm_policy: LlmPolicy::LocalOnly,
        read_groups: vec![],
    };
    let store = &server.engine.store;
    let collection = store
        .create_project_collection(LOCAL_WORKSPACE, &server.project, &new)
        .unwrap()
        .collection;
    let doc = SourceDoc {
        uri: "gateway.md".into(),
        title: "gateway.md".into(),
        kind: DocKind::Markdown,
        language: None,
        text: fact.into(),
    };
    let pipeline = server.engine.pipeline(None).unwrap();
    let stored = store.collection(&collection.id).unwrap().unwrap();
    server
        .engine
        .ingest(&stored, vec![doc].into(), &pipeline, |_, _| {})
        .await
        .unwrap();
    store.documents(&collection.id).unwrap()[0].id.clone()
}

#[tokio::test]
async fn a_source_read_backs_only_while_the_task_has_changed_nothing() {
    for writes in [false, true] {
        let (url, current) = swappable_model().await;
        let server = server_on(url, None).await;
        let input = json!({"source": add_source(&server, FACT).await}).to_string();
        let read = ("read_source", input.as_str());
        let calls = if writes {
            vec![WRITE_FACT, read]
        } else {
            vec![read]
        };
        *current.lock().unwrap() = router(options(&calls, Some(FACT)));
        server.switch(true).await;
        let task = server.start("a").await;
        if writes {
            server.approve(&task).await;
            let ended = server.ended_unchecked(&task).await;
            assert_eq!(ended["actions"][1]["state"], "done", "{ended}");
        } else {
            let ended = server.ended(&task).await;
            assert_eq!(ended["checked"], true, "{ended}");
        }
    }
}

#[tokio::test]
async fn an_earlier_conversation_backs_nothing() {
    let (url, current) = swappable_model().await;
    let server = server_on(url, None).await;
    let body = json!({"project_id": server.project});
    let (status, earlier) = server.call("POST", "/v1/conversations", body).await;
    assert_eq!(status, StatusCode::CREATED, "{earlier}");
    let earlier = earlier["id"].as_str().unwrap();
    let said = NewMessage {
        role: MessageRole::Assistant,
        parts: vec![Part::text(FACT)],
        status: MessageStatus::Done,
        ..NewMessage::default()
    };
    server
        .engine
        .store
        .add_message(LOCAL_WORKSPACE, earlier, &said, "owner")
        .unwrap();
    let input = json!({"conversation": earlier}).to_string();
    let calls = [("read_conversation", input.as_str())];
    *current.lock().unwrap() = router(options(&calls, Some(FACT)));
    server.switch(true).await;
    let task = server.start("a").await;
    let ended = server.ended_unchecked(&task).await;
    assert_eq!(ended["actions"][0]["state"], "done", "{ended}");
}

async fn being_checked() -> (Server, Value, Arc<Notify>) {
    let (asked, release) = (Arc::new(Notify::new()), Arc::new(Notify::new()));
    let judge = held_judge(Arc::clone(&asked), Arc::clone(&release)).await;
    let url = model(&[READ_GATEWAY], Some(FACT)).await;
    let server = server_on(url, Some(judge)).await;
    std::fs::write(server.folder.path().join("gateway.txt"), FACT).unwrap();
    server.switch(true).await;
    let task = server.start("a").await;
    tokio::time::timeout(Duration::from_secs(30), asked.notified())
        .await
        .expect("the checker was asked");
    (server, task, release)
}

#[tokio::test]
async fn stop_during_the_check_ends_the_task_without_waiting_for_the_checker() {
    let (server, task, release) = being_checked().await;
    let path = format!("/v1/agent-tasks/{}/stop", task["id"].as_str().unwrap());
    let (status, answer) = server.call("POST", &path, Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let ended = server.ended_unchecked(&task).await;
    assert_eq!(ended["ending"], "stopped", "{ended}");
    release.notify_one();
}

#[tokio::test]
async fn a_change_during_the_check_ends_the_task_as_changed_and_unchecked() {
    let (server, task, release) = being_checked().await;
    server.change_project(ProjectChange {
        llm_policy: Some(LlmPolicy::AskEachTime),
        ..Default::default()
    });
    release.notify_one();
    let ended = server.ended_unchecked(&task).await;
    assert_eq!(ended["ending"], "changed", "{ended}");
}

#[tokio::test]
async fn a_checker_that_fails_leaves_the_answer_whole_and_unchecked() {
    let failing = MockOptions {
        fail_every: Some(1),
        ..MockOptions::default()
    };
    let judge = served(router(failing)).await;
    let url = model(&[READ_GATEWAY], Some(FACT)).await;
    let server = server_on(url, Some(judge)).await;
    std::fs::write(server.folder.path().join("gateway.txt"), FACT).unwrap();
    server.switch(true).await;
    let task = server.start("a").await;
    let ended = server.ended_unchecked(&task).await;
    assert_eq!(ended["ending"], "answered", "{ended}");
    let parts = server.answer_parts(&task).await;
    assert_eq!(parts[0]["text"], FACT, "{parts}");
}

#[tokio::test]
async fn a_start_is_refused_when_what_was_shown_is_no_longer_true() {
    let url = model(&[], Some(FACT)).await;
    let server = server_on(url, None).await;
    server.switch(true).await;
    let offer_path = format!("/v1/conversations/{}/agent-offer", server.conversation);
    let (status, offer) = server.call("GET", &offer_path, Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{offer}");
    let shown = json!({
        "connection_id": offer["connection_id"],
        "model": offer["model"],
        "host": offer["host"],
        "folder": offer["folder"],
    });
    for part in ["connection_id", "model", "host", "folder"] {
        let mut stale = shown.clone();
        stale[part] = json!("another");
        let body = json!({"request_id": part, "text": "write the note", "shown": stale});
        let (status, answer) = server.call("POST", &server.tasks(), body).await;
        assert_eq!(status, StatusCode::CONFLICT, "{part}: {answer}");
    }
    let body = json!({"request_id": "as shown", "text": "write the note", "shown": shown});
    let (status, answer) = server.call("POST", &server.tasks(), body).await;
    assert_eq!(status, StatusCode::CREATED, "{answer}");
}
