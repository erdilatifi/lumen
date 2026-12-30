#[path = "../connections/stub.rs"]
pub mod stub;

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::extract::Request;
use axum::http::StatusCode;
use axum::middleware::{Next, from_fn};
use lumen_server::Engine;
use lumen_server::mock::{MockOptions, router};
use lumen_store::{
    AgentTask, AgentTaskState, ConnectionStatus, LOCAL_WORKSPACE, ProjectChange, Role,
};
use serde_json::{Value, json};
use stub::{Keychain, open, send};
use tokio::sync::Notify;
use tower::ServiceExt;

pub struct Server {
    pub engine: Arc<Engine>,
    pub admin: String,
    pub project: String,
    pub conversation: String,
    pub connection: String,
    pub folder: tempfile::TempDir,
    pub data: tempfile::TempDir,
}

pub fn options(calls: &[(&str, &str)], reply: Option<&str>) -> MockOptions {
    MockOptions {
        reply: reply.map(str::to_string),
        calls: calls
            .iter()
            .map(|(name, input)| ((*name).to_string(), (*input).to_string()))
            .collect(),
        ..MockOptions::default()
    }
}

pub async fn served(app: Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/v1", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    url
}

pub async fn model(calls: &[(&str, &str)], reply: Option<&str>) -> String {
    served(router(options(calls, reply))).await
}

pub async fn swappable_model() -> (String, Arc<Mutex<Router>>) {
    let current = Arc::new(Mutex::new(router(MockOptions::default())));
    let held = Arc::clone(&current);
    let app = Router::new().fallback(move |request: Request| {
        let now = held.lock().unwrap().clone();
        async move { now.oneshot(request).await }
    });
    (served(app).await, current)
}

pub async fn held_judge(asked: Arc<Notify>, release: Arc<Notify>) -> String {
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

pub fn key(engine: &Engine, name: &str, groups: &[&str], role: Role) -> String {
    let key = lumen_server::api::guard::generate_key();
    let hash = lumen_server::api::guard::hash_key(&key);
    let groups: Vec<String> = groups.iter().map(|g| (*g).to_string()).collect();
    engine
        .store
        .insert_api_key(name, &key[..12], &hash, &groups, Some(role))
        .unwrap();
    key
}

pub async fn call(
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

pub async fn can_use_tools(engine: &Arc<Engine>, connection: &Value, works: &str) {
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

pub async fn server(calls: &[(&str, &str)]) -> Server {
    server_saying(calls, None).await
}

pub async fn server_saying(calls: &[(&str, &str)], reply: Option<&str>) -> Server {
    server_on(model(calls, reply).await, None).await
}

pub async fn server_on(url: String, judge: Option<String>) -> Server {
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
    pub async fn call(&self, method: &str, path: &str, body: Value) -> (StatusCode, Value) {
        call(&self.engine, &self.admin, method, path, body).await
    }

    pub async fn use_folder(&self, path: &Path) {
        let body = json!({"path": path});
        let route = format!("/v1/projects/{}/folder", self.project);
        let (status, answer) = self.call("PUT", &route, body).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
    }

    pub async fn switch(&self, on: bool) {
        let (status, answer) = self
            .call("PUT", "/v1/agent/settings", json!({"enabled": on}))
            .await;
        assert_eq!(status, StatusCode::OK, "{answer}");
    }

    pub fn tasks(&self) -> String {
        format!("/v1/conversations/{}/agent-tasks", self.conversation)
    }

    pub fn offer(&self) -> String {
        format!("/v1/conversations/{}/agent-offer", self.conversation)
    }

    pub async fn start(&self, request: &str) -> Value {
        let body = json!({"request_id": request, "text": "write the note"});
        let (status, task) = self.call("POST", &self.tasks(), body).await;
        assert_eq!(status, StatusCode::CREATED, "{task}");
        task
    }

    pub async fn until(&self, task: &Value, ready: impl Fn(&Value) -> bool) -> Value {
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

    pub async fn approve(&self, task: &Value) {
        let waiting = self.waiting(task).await;
        let action = waiting["waiting"][0]["action_id"].as_str().unwrap();
        let path = format!("/v1/actions/{action}/answer");
        let (status, answer) = self.call("POST", &path, json!({"answer": "once"})).await;
        assert!(status.is_success(), "{answer}");
    }

    pub async fn ended_unchecked(&self, task: &Value) -> Value {
        let ended = self.ended(task).await;
        let parts = self.answer_parts(task).await;
        assert_eq!(ended["checked"], false, "{ended} {parts}");
        assert_eq!(parts[0]["label"], "unchecked", "{parts}");
        ended
    }

    pub async fn waiting(&self, task: &Value) -> Value {
        self.until(task, |seen| {
            seen["waiting"].as_array().is_some_and(|w| !w.is_empty())
        })
        .await
    }

    pub async fn ended(&self, task: &Value) -> Value {
        self.until(task, |seen| seen["state"] != "running").await
    }

    pub async fn answer_text(&self) -> String {
        let path = format!("/v1/conversations/{}/messages", self.conversation);
        let (status, messages) = self.call("GET", &path, Value::Null).await;
        assert_eq!(status, StatusCode::OK, "{messages}");
        messages.to_string()
    }

    pub async fn answer_parts(&self, task: &Value) -> Value {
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

    pub fn stored(&self, task: &Value) -> AgentTask {
        self.engine
            .store
            .agent_task(LOCAL_WORKSPACE, task["id"].as_str().unwrap())
            .unwrap()
            .unwrap()
    }

    pub async fn stored_end(&self, task: &Value) -> AgentTask {
        for _ in 0..600 {
            let seen = self.stored(task);
            if seen.state != AgentTaskState::Running {
                return seen;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the task did not end");
    }

    pub fn change_project(&self, change: ProjectChange) {
        self.engine
            .store
            .update_project(LOCAL_WORKSPACE, &self.project, &change)
            .unwrap();
    }

    pub async fn started_by_another(&self) -> (Value, String) {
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

    pub async fn ended_as_changed(&self, task: &Value, about: &str) {
        let ended = self.stored_end(task).await;
        assert_eq!(ended.ending.as_deref(), Some("changed"), "{ended:?}");
        assert!(ended.note.contains(about), "{ended:?}");
        assert!(!self.written());
    }

    pub fn written(&self) -> bool {
        self.folder.path().join("note.txt").exists()
    }
}
