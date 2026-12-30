#[allow(dead_code)]
#[path = "connections/stub.rs"]
mod stub;

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::http::Request;
use lumen_core::now_ms;
use lumen_core::types::LlmPolicy;
use lumen_server::Engine;
use lumen_server::mock::{MockOptions, router};
use lumen_store::{
    ConnectionStatus, ConversationSearch, DEFAULT_PROJECT, LOCAL_WORKSPACE, MessageRole,
    MessageStatus, NewMessage, NewSource, Part, Role,
};
use serde_json::{Value, json};
use stub::{KEY, Keychain, open};
use tokio::runtime::Runtime;
use tower::ServiceExt;

const DAYS: usize = 14;
const FILES: usize = 40;
const REPLACED_PER_DAY: usize = 4;
const EDITED_PER_DAY: usize = 4;
const RESTART_EVERY: usize = 3;
const REPORTS_KEPT: usize = 3;
const DAY_MS: i64 = 86_400_000;
const SETTLED_AFTER_DAY: usize = 4;
const MEMORY_GROWTH_KB: u64 = 128 * 1024;

struct Lumen {
    engine: Arc<Engine>,
    runtime: Option<Runtime>,
}

impl Drop for Lumen {
    fn drop(&mut self) {
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}

impl Lumen {
    async fn open(data: &Path) -> Self {
        let engine = open(data, Vec::new(), &Keychain::default(), |config| {
            config.rate_per_minute = 60_000;
            config.verify_open = true;
            config.retention_days = 7;
        });
        engine.load_connections().await.unwrap();
        let runtime = Some(Runtime::new().unwrap());
        Self { engine, runtime }
    }

    async fn close(mut self, data: &Path) {
        let runtime = self.runtime.take().unwrap();
        tokio::task::spawn_blocking(move || runtime.shutdown_timeout(Duration::from_secs(30)))
            .await
            .unwrap();
        drop(self);
        assert!(!lumen_store::in_use(data), "Lumen is still open");
    }

    async fn send(&self, method: &str, uri: &str, body: Value) -> Value {
        let request = Request::builder()
            .method(method)
            .uri(uri)
            .header("content-type", "application/json")
            .header("authorization", format!("Bearer {KEY}"));
        let body = match body {
            Value::Null => Body::empty(),
            body => Body::from(body.to_string()),
        };
        let answered =
            lumen_server::api::router(self.engine.clone()).oneshot(request.body(body).unwrap());
        let response = self
            .runtime
            .as_ref()
            .unwrap()
            .spawn(answered)
            .await
            .unwrap()
            .unwrap();
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), 64 << 20)
            .await
            .unwrap();
        assert!(
            status.is_success(),
            "{method} {uri}: {status} {}",
            String::from_utf8_lossy(&bytes)
        );
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    }

    async fn task(&self, id: &str) -> Value {
        self.send("GET", &format!("/v1/agent-tasks/{id}"), Value::Null)
            .await
    }

    async fn task_when(&self, id: &str, ready: impl Fn(&Value) -> bool) -> Value {
        for _ in 0..1_200 {
            let task = self.task(id).await;
            if ready(&task) {
                return task;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the task did not get there in a minute");
    }
}

struct Model {
    url: String,
    answers: Arc<Mutex<Router>>,
}

impl Model {
    async fn start() -> Self {
        let answers = Arc::new(Mutex::new(router(MockOptions::default())));
        let held = Arc::clone(&answers);
        let app = Router::new().fallback(move |request: Request<Body>| {
            let now = held.lock().unwrap().clone();
            async move { now.oneshot(request).await }
        });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        Self { url, answers }
    }

    fn will_write(&self, path: &str, text: &str) {
        let input = json!({ "path": path, "text": text }).to_string();
        *self.answers.lock().unwrap() = router(MockOptions {
            calls: vec![("write_project_file".into(), input)],
            ..MockOptions::default()
        });
    }
}

struct Report {
    day: usize,
    task: String,
    action: String,
}

struct Work {
    model: Model,
    folder: PathBuf,
    project: String,
}

impl Work {
    async fn start(lumen: &Lumen, folder: PathBuf) -> Self {
        let model = Model::start().await;
        std::fs::create_dir(&folder).unwrap();
        let body = json!({ "provider": "mine", "base_url": model.url, "model": "m1" });
        let connection = lumen.send("POST", "/v1/connections", body).await;
        let id = connection["id"].as_str().unwrap();
        let mut capabilities = connection["capabilities"].clone();
        capabilities["tools"] = json!("works");
        lumen
            .engine
            .store
            .record_connection_check(
                LOCAL_WORKSPACE,
                id,
                ConnectionStatus::Working,
                &capabilities,
            )
            .unwrap();
        lumen.engine.load_connections().await.unwrap();
        let body = json!({ "name": "reports", "default_connection_id": id });
        let project = lumen.send("POST", "/v1/projects", body).await;
        let project = project["id"].as_str().unwrap().to_owned();
        let route = format!("/v1/projects/{project}/folder");
        lumen.send("PUT", &route, json!({ "path": folder })).await;
        let on = json!({ "enabled": true });
        lumen.send("PUT", "/v1/agent/settings", on).await;
        Self {
            model,
            folder,
            project,
        }
    }

    fn file(&self, day: usize) -> PathBuf {
        self.folder.join(format!("day-{day}.txt"))
    }

    async fn ask(&self, lumen: &Lumen, day: usize) -> Report {
        self.model
            .will_write(&format!("day-{day}.txt"), &format!("report {day}"));
        let body = json!({ "project_id": self.project });
        let conversation = lumen.send("POST", "/v1/conversations", body).await;
        let route = format!(
            "/v1/conversations/{}/agent-tasks",
            conversation["id"].as_str().unwrap()
        );
        let body = json!({ "request_id": format!("day {day}"), "text": "write the report" });
        let started = lumen.send("POST", &route, body).await;
        let task = started["id"].as_str().unwrap().to_owned();
        let waiting = lumen
            .task_when(&task, |task| {
                !task["waiting"].as_array().unwrap().is_empty()
            })
            .await;
        let action = waiting["waiting"][0]["action_id"].as_str().unwrap();
        Report {
            day,
            action: action.to_owned(),
            task,
        }
    }

    async fn allow(&self, lumen: &Lumen, report: &Report) {
        let route = format!("/v1/actions/{}/answer", report.action);
        lumen
            .send("POST", &route, json!({ "answer": "once" }))
            .await;
        lumen
            .task_when(&report.task, |task| task["state"] != "running")
            .await;
        self.as_written(lumen, report).await;
    }

    async fn undo(&self, lumen: &Lumen, report: &Report) {
        let route = format!("/v1/actions/{}/undo", report.action);
        let told = lumen.send("POST", &route, json!({})).await;
        assert_eq!(told["outcome"], "ended", "{told}");
        self.as_undone(lumen, report).await;
    }

    async fn as_written(&self, lumen: &Lumen, report: &Report) {
        let task = lumen.task(&report.task).await;
        assert_eq!(task["ending"], "answered", "{task}");
        assert_eq!(task["actions"][0]["state"], "done", "{task}");
        let text = std::fs::read_to_string(self.file(report.day)).unwrap();
        assert_eq!(text, format!("report {}", report.day));
    }

    async fn as_undone(&self, lumen: &Lumen, report: &Report) {
        let task = lumen.task(&report.task).await;
        assert_eq!(task["actions"][0]["state"], "undone", "{task}");
        assert!(!self.file(report.day).exists());
    }

    async fn as_cut_off(&self, lumen: &Lumen, report: &Report) {
        let task = lumen.task(&report.task).await;
        assert_eq!(task["state"], "interrupted", "{task}");
        assert_eq!(task["waiting"], json!([]), "{task}");
        assert_eq!(task["actions"][0]["state"], "refused", "{task}");
        assert!(!self.file(report.day).exists());
    }
}

async fn synced(lumen: &Lumen, source: &str) {
    let route = format!("/v1/sources/{source}");
    lumen
        .send("POST", &format!("{route}/sync"), Value::Null)
        .await;
    for _ in 0..12_000 {
        if lumen.send("GET", &route, Value::Null).await["state"] != "reading" {
            return;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("the folder was still being read after a minute");
}

fn word(number: usize) -> String {
    let letter = |n: usize| char::from(b'a' + (n % 26) as u8);
    format!("zq{}{}", letter(number / 26), letter(number))
}

fn name(number: usize) -> String {
    format!("{}.md", word(number))
}

fn write(folder: &Path, number: usize, revision: usize) {
    let word = word(number);
    std::fs::write(
        folder.join(name(number)),
        format!("# {word}\n\nThe shelf marked {word} holds crate number {revision}."),
    )
    .unwrap();
}

async fn found(lumen: &Lumen, number: usize) -> Vec<(String, String)> {
    let body = json!({ "collection": "docs", "query": word(number) });
    let reply = lumen.send("POST", "/v1/retrieve", body).await;
    reply["hits"]
        .as_array()
        .unwrap()
        .iter()
        .map(|hit| {
            (
                hit["document_uri"].as_str().unwrap().to_owned(),
                hit["chunk"]["text"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

fn talk(engine: &Engine, day: usize) {
    let store = &engine.store;
    let conversation = store
        .create_conversation(
            LOCAL_WORKSPACE,
            DEFAULT_PROJECT,
            &format!("day {day}"),
            "owner",
        )
        .unwrap();
    let message = |role, parent_id, text: String| {
        let new = NewMessage {
            parent_id,
            role,
            parts: vec![Part::text(text)],
            answer_kind: None,
            connection_id: None,
            model: None,
            status: MessageStatus::Done,
        };
        store
            .add_message(LOCAL_WORKSPACE, &conversation.id, &new, "owner")
            .unwrap()
            .id
    };
    let asked = message(
        MessageRole::User,
        None,
        format!("What changed on day {day}?"),
    );
    message(
        MessageRole::Assistant,
        Some(asked),
        format!("Four files changed on day {day}."),
    );
}

fn sleep_a_day(data: &Path) {
    let database = rusqlite::Connection::open(data.join("lumen.db")).unwrap();
    for table in ["jobs", "indexes", "messages", "agent_tasks"] {
        database
            .execute(
                &format!("UPDATE {table} SET heartbeat_at = heartbeat_at - ?1"),
                [DAY_MS],
            )
            .unwrap();
    }
    for table in [
        "traces",
        "conversations",
        "messages",
        "agent_tasks",
        "actions",
    ] {
        database
            .execute(
                &format!("UPDATE {table} SET created_at = created_at - ?1"),
                [DAY_MS],
            )
            .unwrap();
    }
}

fn resident_kb() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|line| line.starts_with("VmRSS:"))?;
    line.split_whitespace().nth(1)?.parse().ok()
}

fn healthy(data: &Path) {
    let database = rusqlite::Connection::open(data.join("lumen.db")).unwrap();
    let verdict: String = database
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .unwrap();
    assert_eq!(verdict, "ok");
    let mut broken = database.prepare("PRAGMA foreign_key_check").unwrap();
    assert!(!broken.exists([]).unwrap(), "a row points at nothing");
}

#[tokio::test(flavor = "multi_thread")]
async fn fourteen_days_of_use_lose_nothing_and_leave_a_clean_database() {
    let root = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let data = root.path().join("data");
    let folder = root.path().join("notes");
    std::fs::create_dir(&folder).unwrap();
    let mut files: VecDeque<(usize, usize)> = (0..FILES).map(|number| (number, 0)).collect();
    for &(number, revision) in &files {
        write(&folder, number, revision);
    }
    std::fs::create_dir(&data).unwrap();
    let mut running = Lumen::open(&data).await;
    let hash = lumen_server::api::guard::hash_key(KEY);
    running
        .engine
        .store
        .insert_api_key("owner", &KEY[..12], &hash, &["*".into()], Some(Role::Admin))
        .unwrap();
    let work = Work::start(&running, root.path().join("reports")).await;
    let collection = running
        .engine
        .store
        .create_collection("docs", LlmPolicy::LocalOnly)
        .unwrap();
    let location = folder.canonicalize().unwrap().display().to_string();
    let new = NewSource {
        project_id: DEFAULT_PROJECT.into(),
        collection_id: collection.id.clone(),
        location: location.trim_start_matches(r"\\?\").into(),
        ..NewSource::default()
    };
    let source = running
        .engine
        .store
        .create_source(LOCAL_WORKSPACE, &new, "owner")
        .unwrap()
        .id;
    synced(&running, &source).await;

    let mut next = FILES;
    let mut settled = None;
    let mut written = VecDeque::new();
    let mut undone = Vec::new();
    let mut cut_off = Vec::new();
    for day in 1..=DAYS {
        let gone: Vec<usize> = files.drain(..REPLACED_PER_DAY).map(|(n, _)| n).collect();
        for &number in &gone {
            std::fs::remove_file(folder.join(name(number))).unwrap();
        }
        for file in files.iter_mut().take(EDITED_PER_DAY) {
            file.1 = day;
            write(&folder, file.0, day);
        }
        for number in next..next + REPLACED_PER_DAY {
            write(&folder, number, day);
            files.push_back((number, day));
        }
        next += REPLACED_PER_DAY;

        synced(&running, &source).await;
        talk(&running.engine, day);

        let (edited, revision) = files[0];
        let hits = found(&running, edited).await;
        assert!(
            hits.iter().any(|(uri, text)| uri.ends_with(&name(edited))
                && text.contains(&format!("crate number {revision}."))),
            "day {day}: the newest text is not found: {hits:?}"
        );
        for &number in &gone {
            let hits = found(&running, number).await;
            assert!(
                hits.iter().all(|(uri, _)| !uri.ends_with(&name(number))),
                "day {day}: a deleted file is still found"
            );
        }

        let report = work.ask(&running, day).await;
        if day % RESTART_EVERY == 0 {
            running.close(&data).await;
            sleep_a_day(&data);
            running = Lumen::open(&data).await;
            running.engine.store.expire_leases(now_ms()).unwrap();
            work.as_cut_off(&running, &report).await;
            cut_off.push(report);
        } else {
            sleep_a_day(&data);
            running.engine.store.expire_leases(now_ms()).unwrap();
            work.allow(&running, &report).await;
            written.push_back(report);
        }
        if written.len() > REPORTS_KEPT {
            let old = written.pop_front().unwrap();
            work.undo(&running, &old).await;
            undone.push(old);
        }
        if day == SETTLED_AFTER_DAY {
            settled = resident_kb();
        }
    }

    for report in &written {
        work.as_written(&running, report).await;
    }
    for report in &undone {
        work.as_undone(&running, report).await;
    }
    for report in &cut_off {
        work.as_cut_off(&running, report).await;
    }

    let documents = running.engine.store.documents(&collection.id).unwrap();
    assert_eq!(documents.len(), FILES);
    for &(number, revision) in &files {
        let hits = found(&running, number).await;
        assert!(
            hits.iter().any(|(uri, text)| uri.ends_with(&name(number))
                && text.contains(&format!("crate number {revision}."))),
            "{} is lost or stale: {hits:?}",
            name(number)
        );
    }
    let talks = ConversationSearch {
        project: Some(DEFAULT_PROJECT.into()),
        ..Default::default()
    };
    let conversations = running
        .engine
        .store
        .conversations(LOCAL_WORKSPACE, &talks)
        .unwrap();
    assert_eq!(conversations.len(), DAYS);
    for conversation in conversations {
        let messages = running
            .engine
            .store
            .messages(LOCAL_WORKSPACE, &conversation.id)
            .unwrap();
        assert_eq!(messages.len(), 2, "{}", conversation.title);
    }
    if let (Some(before), Some(after)) = (settled, resident_kb()) {
        assert!(
            after < before + MEMORY_GROWTH_KB,
            "memory grew from {before} kB to {after} kB"
        );
    }
    running.close(&data).await;
    healthy(&data);
}
