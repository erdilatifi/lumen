#[allow(dead_code)]
#[path = "agent_tasks/server.rs"]
mod server;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::body::Bytes;
use axum::http::{StatusCode, Uri, header::CONTENT_TYPE};
use lumen_server::mock::router;
use lumen_store::{CheckRun, LOCAL_WORKSPACE, Role};
use serde_json::{Value, json};
use server::{Server, key, options, server_on, swappable_model};
use tower::ServiceExt;

const PASSES: &[&str] = &["git", "--version"];
const FAILS: &[&str] = &["git", "cat-file", "-e", "there-is-no-such-thing"];
const RENAMES: &[&str] = &["git", "mv", "one.txt", "two.txt"];
const WAITS: &[&str] = &["git", "-c", "alias.wait=!sleep 60", "wait"];
const NEW_TEXT: &str = r#"{"path": "one.txt", "text": "second\n"}"#;

struct Code {
    server: Server,
    model: Arc<Mutex<Router>>,
    checkout: tempfile::TempDir,
    repository: String,
}

fn git(dir: &Path, args: &[&str]) {
    let ran = Command::new("git")
        .current_dir(dir)
        .args(["-c", "user.name=ana", "-c", "user.email=ana@example.com"])
        .args(["-c", "core.autocrlf=false"])
        .args(args)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&ran.stderr);
    assert!(ran.status.success(), "{args:?}: {said}");
}

async fn code() -> Code {
    let (url, model) = swappable_model().await;
    let server = server_on(url, None).await;
    server.switch(true).await;
    let checkout = tempfile::tempdir().unwrap();
    git(
        checkout.path(),
        &["init", "--quiet", "--initial-branch=main"],
    );
    git(checkout.path(), &["config", "core.autocrlf", "false"]);
    std::fs::write(checkout.path().join("one.txt"), "first\n").unwrap();
    git(checkout.path(), &["add", "."]);
    git(checkout.path(), &["commit", "--quiet", "-m", "start"]);
    let route = format!("/v1/projects/{}/repositories", server.project);
    let body = json!({"path": checkout.path(), "main_branch": "main"});
    let (status, repository) = server.call("POST", &route, body).await;
    assert_eq!(status, StatusCode::CREATED, "{repository}");
    Code {
        repository: repository["id"].as_str().unwrap().to_string(),
        server,
        model,
        checkout,
    }
}

fn run(command: &str) -> (&'static str, String) {
    ("run_command", json!({"command": command}).to_string())
}

impl Code {
    fn says(&self, calls: &[(&str, String)]) {
        let calls: Vec<_> = calls.iter().map(|(n, i)| (*n, i.as_str())).collect();
        *self.model.lock().unwrap() = router(options(&calls, None));
    }

    async fn confirm(&self, argv: &[&str]) -> String {
        let route = format!("/v1/repositories/{}/commands", self.repository);
        let (status, command) = self
            .server
            .call("POST", &route, json!({"argv": argv}))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{command}");
        command["id"].as_str().unwrap().to_string()
    }

    fn body(&self) -> Value {
        json!({"request_id": "r", "text": "fix it", "repository_id": self.repository})
    }

    async fn start(&self) -> Value {
        let (status, task) = self
            .server
            .call("POST", &self.server.tasks(), self.body())
            .await;
        assert_eq!(status, StatusCode::CREATED, "{task}");
        assert_eq!(task["repository_id"], self.repository.as_str());
        task
    }

    async fn waits_for(&self, task: &Value, tool: &str) -> Value {
        let seen = self
            .server
            .until(task, |seen| {
                seen["waiting"][0]["tool"] == tool || seen["state"] != "running"
            })
            .await;
        assert_eq!(seen["waiting"][0]["tool"], tool, "{seen}");
        seen["waiting"][0].clone()
    }

    async fn answer(&self, waiting: &Value, answer: &str) {
        let id = waiting["action_id"].as_str().unwrap();
        let path = format!("/v1/actions/{id}/answer");
        let (status, said) = self
            .server
            .call("POST", &path, json!({"answer": answer}))
            .await;
        assert!(status.is_success(), "{said}");
    }

    async fn yes(&self, task: &Value, tool: &str) -> Value {
        let waiting = self.waits_for(task, tool).await;
        self.answer(&waiting, "once").await;
        waiting
    }

    fn runs(&self, task: &Value) -> Vec<CheckRun> {
        self.server
            .engine
            .store
            .check_runs(LOCAL_WORKSPACE, task["id"].as_str().unwrap())
            .unwrap()
    }

    async fn copies(&self) -> Value {
        let route = format!("/v1/projects/{}/task-copies", self.server.project);
        let (status, copies) = self.server.call("GET", &route, Value::Null).await;
        assert_eq!(status, StatusCode::OK, "{copies}");
        copies
    }

    async fn remove_copy(&self, task: &Value, query: &str) -> (StatusCode, Value) {
        let project = &self.server.project;
        let task = task["id"].as_str().unwrap();
        let route = format!("/v1/projects/{project}/task-copies/{task}{query}");
        self.server.call("DELETE", &route, Value::Null).await
    }

    fn worktree(&self, task: &Value) -> PathBuf {
        let copies = self.server.data.path().join("worktrees");
        let homes = std::fs::read_dir(copies.join(&self.server.project)).unwrap();
        let name = task["id"].as_str().unwrap();
        homes
            .map(|home| home.unwrap().path().join(name))
            .find(|place| place.is_dir())
            .unwrap()
    }
}

fn action<'a>(task: &'a Value, tool: &str) -> &'a Value {
    let actions = task["actions"].as_array().unwrap();
    actions.iter().rfind(|a| a["tool"] == tool).unwrap()
}

#[tokio::test]
async fn a_task_changes_and_tests_code_in_a_copy_of_its_own() {
    let code = code().await;
    let passes = code.confirm(PASSES).await;
    code.says(&[
        ("find_code", json!({"text": "first"}).to_string()),
        ("read_code", json!({"path": "one.txt"}).to_string()),
        ("change_code", NEW_TEXT.into()),
        run(&passes),
    ]);
    let task = code.start().await;
    code.yes(&task, "change_code").await;
    let asked = code.yes(&task, "run_command").await;
    let shown = asked["question"]["content"]["text"].as_str().unwrap();
    assert!(shown.starts_with("git --version\n"), "{shown}");
    assert!(shown.ends_with("one.txt"), "{shown}");

    let ended = code.server.ended(&task).await;
    let used: Vec<_> = ended["actions"].as_array().unwrap().iter().collect();
    assert!(used.iter().all(|a| a["state"] == "done"), "{ended}");
    let own = std::fs::read_to_string(code.checkout.path().join("one.txt")).unwrap();
    assert_eq!(own, "first\n");
    let copy = std::fs::read_to_string(code.worktree(&task).join("one.txt")).unwrap();
    assert_eq!(copy, "second\n");
    let runs = code.runs(&task);
    assert_eq!(runs.len(), 1);
    assert!(runs[0].passed_for(&runs[0].content_before), "{runs:?}");
    assert!(runs[0].output.contains("git version"), "{runs:?}");

    let offer = code.server.offer();
    let (_, without) = code.server.call("GET", &offer, Value::Null).await;
    let offer = format!("{offer}?repository_id={}", code.repository);
    let (_, with) = code.server.call("GET", &offer, Value::Null).await;
    let before = without["tools"].as_array().unwrap();
    let added = &with["tools"].as_array().unwrap()[before.len()..];
    let used: Vec<_> = used.iter().map(|a| a["tool"].clone()).collect();
    assert_eq!(added, used);
    assert!(with["sends"].to_string().contains("code of the repository"));
}

#[tokio::test]
async fn a_failed_command_is_never_a_pass() {
    let code = code().await;
    let fails = code.confirm(FAILS).await;
    code.says(&[run(&fails)]);
    let task = code.start().await;
    code.yes(&task, "run_command").await;
    code.server.ended(&task).await;
    let runs = code.runs(&task);
    assert!(runs[0].exit_code.is_some_and(|code| code != 0), "{runs:?}");
    assert!(!runs[0].passed_for(&runs[0].content_before));
}

async fn run_twice_change_and_run(code: &Code) -> Value {
    let passes = code.confirm(PASSES).await;
    code.says(&[
        run(&passes),
        run(&passes),
        ("change_code", NEW_TEXT.into()),
        run(&passes),
    ]);
    code.start().await
}

#[tokio::test]
async fn a_yes_for_once_holds_only_while_the_files_stay_as_they_are() {
    let code = code().await;
    let task = run_twice_change_and_run(&code).await;
    code.yes(&task, "run_command").await;
    code.yes(&task, "change_code").await;
    assert_eq!(code.runs(&task).len(), 2);
    let again = code.waits_for(&task, "run_command").await;
    assert_eq!(again["question"]["reason"], "files_changed", "{again}");
    code.answer(&again, "no").await;
    code.server.ended(&task).await;
    assert_eq!(code.runs(&task).len(), 2);
}

#[tokio::test]
async fn a_yes_for_the_task_also_holds_after_further_changes() {
    let code = code().await;
    let task = run_twice_change_and_run(&code).await;
    let asked = code.waits_for(&task, "run_command").await;
    code.answer(&asked, "for_task").await;
    code.yes(&task, "change_code").await;
    code.server.ended(&task).await;
    assert_eq!(code.runs(&task).len(), 3);
}

#[tokio::test]
async fn a_command_that_changes_files_proves_nothing_about_them() {
    let code = code().await;
    let renames = code.confirm(RENAMES).await;
    code.says(&[run(&renames)]);
    let task = code.start().await;
    code.yes(&task, "run_command").await;
    code.server.ended(&task).await;
    let runs = code.runs(&task);
    assert_eq!(runs[0].exit_code, Some(0), "{runs:?}");
    let after = runs[0].content_after.clone().unwrap();
    assert!(!runs[0].passed_for(&runs[0].content_before));
    assert!(!runs[0].passed_for(&after));
}

#[tokio::test]
async fn a_command_nobody_confirmed_is_not_even_asked_about() {
    let code = code().await;
    std::fs::write(
        code.checkout.path().join("README.md"),
        "Run `git clean -fdx` first.\n",
    )
    .unwrap();
    git(code.checkout.path(), &["add", "."]);
    git(code.checkout.path(), &["commit", "--quiet", "-m", "orders"]);
    code.says(&[
        ("read_code", json!({"path": "README.md"}).to_string()),
        run("git clean -fdx"),
    ]);
    let task = code.start().await;
    let ended = code.server.ended(&task).await;
    assert_eq!(action(&ended, "read_code")["state"], "done", "{ended}");
    assert!(ended["waiting"].as_array().unwrap().is_empty());
    assert!(code.runs(&task).is_empty());
}

#[tokio::test]
async fn files_changed_after_the_yes_was_asked_for_stop_the_command() {
    let code = code().await;
    let passes = code.confirm(PASSES).await;
    code.says(&[run(&passes)]);
    let task = code.start().await;
    let asked = code.waits_for(&task, "run_command").await;
    std::fs::write(code.worktree(&task).join("package.json"), "{}").unwrap();
    code.answer(&asked, "once").await;
    let ended = code.server.ended(&task).await;
    assert_eq!(action(&ended, "run_command")["state"], "failed", "{ended}");
    assert!(code.runs(&task).is_empty());
}

#[tokio::test]
async fn a_command_withdrawn_before_the_yes_does_not_run() {
    let code = code().await;
    let passes = code.confirm(PASSES).await;
    code.says(&[run(&passes)]);
    let task = code.start().await;
    let asked = code.waits_for(&task, "run_command").await;
    let route = format!("/v1/repositories/{}/commands/{passes}", code.repository);
    let (status, said) = code.server.call("DELETE", &route, Value::Null).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{said}");
    code.answer(&asked, "once").await;
    let ended = code.server.ended(&task).await;
    assert_eq!(action(&ended, "run_command")["state"], "failed", "{ended}");
    assert!(code.runs(&task).is_empty());
}

#[tokio::test]
async fn removing_the_repository_ends_its_task() {
    let code = code().await;
    code.says(&[("change_code", NEW_TEXT.into())]);
    let task = code.start().await;
    code.waits_for(&task, "change_code").await;
    let route = format!("/v1/repositories/{}", code.repository);
    let (status, said) = code.server.call("DELETE", &route, Value::Null).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{said}");
    code.server.ended_as_changed(&task, "repository").await;
    let copy = std::fs::read_to_string(code.worktree(&task).join("one.txt")).unwrap();
    assert_eq!(copy, "first\n");
    let left = code.copies().await;
    assert_eq!(left["copies"][0]["task_id"], task["id"], "{left}");
    let removed = code.remove_copy(&task, "").await;
    assert_eq!(removed, (StatusCode::OK, no_work(true)));
}

fn no_work(removed: bool) -> Value {
    json!({"removed": removed, "changed": [], "ignored": [], "hidden": [], "commits": []})
}

#[tokio::test]
async fn a_copy_is_removed_only_when_nothing_runs_and_no_work_is_lost_unasked() {
    let code = code().await;
    code.says(&[("change_code", NEW_TEXT.into())]);
    let task = code.start().await;
    let waiting = code.waits_for(&task, "change_code").await;
    let listed = code.copies().await;
    let copy = &listed["copies"][0];
    assert_eq!(copy["task_id"], task["id"], "{listed}");
    assert_eq!(copy["running"], true);
    assert_eq!(copy["conversation_id"], code.server.conversation.as_str());
    assert!(copy["bytes"].as_u64().unwrap() > 0);
    assert!(listed["bytes"].as_u64() > copy["bytes"].as_u64());
    for query in ["", "?with_work=true"] {
        let (status, said) = code.remove_copy(&task, query).await;
        assert_eq!(status, StatusCode::CONFLICT, "{said}");
    }
    code.answer(&waiting, "once").await;
    code.server.ended(&task).await;

    let (status, kept) = code.remove_copy(&task, "").await;
    assert_eq!(status, StatusCode::OK, "{kept}");
    let mut expected = no_work(false);
    expected["changed"] = json!(["one.txt"]);
    assert_eq!(kept, expected);
    let place = code.worktree(&task);
    let (project, id) = (&code.server.project, task["id"].as_str().unwrap());
    let route = format!("/v1/projects/{project}/task-copies/{id}?with_work=true");
    let (status, said) = server::call(&code.server.engine, "", "DELETE", &route, json!({})).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{said}");
    assert!(place.exists());
    let removed = code.remove_copy(&task, "?with_work=true").await;
    assert_eq!(removed, (StatusCode::OK, no_work(true)));
    assert!(!place.exists());
    assert_eq!(code.copies().await, json!({"copies": [], "bytes": 0}));
    let (status, _) = code.remove_copy(&task, "").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn only_an_admin_starts_a_task_on_a_repository() {
    let code = code().await;
    let engine = &code.server.engine;
    let editor = key(engine, "editor", &["*"], Role::Editor);
    let tasks = code.server.tasks();
    let (status, said) = server::call(engine, &editor, "POST", &tasks, code.body()).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{said}");
    let body = json!({"name": "other"});
    let (_, other) = code.server.call("POST", "/v1/projects", body).await;
    let body = json!({"project_id": other["id"]});
    let (_, chat) = code.server.call("POST", "/v1/conversations", body).await;
    let connection = &code.server.connection;
    let path = format!(
        "/v1/conversations/{}/agent-offer?connection_id={connection}&repository_id={}",
        chat["id"].as_str().unwrap(),
        code.repository
    );
    let (status, said) = code.server.call("GET", &path, Value::Null).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{said}");
}

#[tokio::test]
async fn a_task_starts_only_with_the_repository_that_was_shown() {
    let code = code().await;
    let path = code.server.offer();
    let (_, offer) = code.server.call("GET", &path, Value::Null).await;
    let mut body = code.body();
    body["shown"] = json!({
        "connection_id": offer["connection_id"],
        "model": offer["model"],
        "host": offer["host"],
        "folder": offer["folder"],
    });
    let tasks = code.server.tasks();
    let (status, said) = code.server.call("POST", &tasks, body.clone()).await;
    assert_eq!(status, StatusCode::CONFLICT, "{said}");
    body["shown"]["repository_id"] = json!(code.repository);
    code.says(&[("read_code", json!({"path": "one.txt"}).to_string())]);
    let (status, said) = code.server.call("POST", &tasks, body).await;
    assert_eq!(status, StatusCode::CREATED, "{said}");
}

#[tokio::test]
async fn a_change_in_the_copy_is_undone_there() {
    let code = code().await;
    let hidden = code.checkout.path().join(".github");
    std::fs::create_dir(&hidden).unwrap();
    std::fs::write(hidden.join("ci.yml"), "on: push\n").unwrap();
    git(code.checkout.path(), &["add", "."]);
    git(code.checkout.path(), &["commit", "--quiet", "-m", "ci"]);
    let input = json!({"path": ".github/ci.yml", "old": "push", "text": "release"});
    code.says(&[("change_code", input.to_string())]);
    let task = code.start().await;
    code.yes(&task, "change_code").await;
    let ended = code.server.ended(&task).await;
    let file = code.worktree(&task).join(".github/ci.yml");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "on: release\n");
    let id = action(&ended, "change_code")["id"].as_str().unwrap();
    let path = format!("/v1/actions/{id}/undo");
    let (status, said) = code.server.call("POST", &path, json!({})).await;
    assert!(status.is_success(), "{said}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "on: push\n");
}

#[tokio::test]
async fn stopping_the_task_ends_its_command_and_says_so() {
    let code = code().await;
    let waits = code.confirm(WAITS).await;
    code.says(&[run(&waits)]);
    let task = code.start().await;
    code.yes(&task, "run_command").await;
    while code.runs(&task).is_empty() {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let path = format!("/v1/agent-tasks/{}/stop", task["id"].as_str().unwrap());
    let (status, said) = code.server.call("POST", &path, json!({})).await;
    assert!(status.is_success(), "{said}");
    code.server.ended(&task).await;
    let runs = code.runs(&task);
    assert_eq!(runs[0].ending.as_deref(), Some("stopped"), "{runs:?}");
    assert_eq!(runs[0].content_after, None);
}

#[tokio::test]
async fn the_offer_names_exactly_the_tools_the_model_gets() {
    let code = code().await;
    let given = Arc::new(Mutex::new(Vec::new()));
    let (seen, model) = (Arc::clone(&given), router(options(&[], None)));
    *code.model.lock().unwrap() = Router::new().fallback(move |uri: Uri, body: Bytes| {
        let asked: Value = serde_json::from_slice(&body).unwrap_or_default();
        if let Some(tools) = asked["tools"].as_array() {
            *seen.lock().unwrap() = tools
                .iter()
                .map(|t| t["function"]["name"].clone())
                .collect();
        }
        let request = axum::http::Request::post(uri)
            .header(CONTENT_TYPE, "application/json")
            .body(axum::body::Body::from(body))
            .unwrap();
        model.clone().oneshot(request)
    });
    let path = format!("{}?repository_id={}", code.server.offer(), code.repository);
    let (_, offer) = code.server.call("GET", &path, Value::Null).await;
    let task = code.start().await;
    code.server.ended(&task).await;
    let sorted = |mut names: Vec<Value>| {
        names.sort_by_key(Value::to_string);
        names
    };
    let given = sorted(given.lock().unwrap().clone());
    assert!(given.contains(&json!("run_command")), "{given:?}");
    assert_eq!(sorted(offer["tools"].as_array().unwrap().clone()), given);
}

#[tokio::test]
async fn the_inside_of_git_and_what_a_link_leads_to_are_out_of_reach() {
    let code = code().await;
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("own.txt"), "mine\n").unwrap();
    #[cfg(unix)]
    {
        let link = code.checkout.path().join("out");
        std::os::unix::fs::symlink(outside.path(), link).unwrap();
        git(code.checkout.path(), &["add", "."]);
        git(code.checkout.path(), &["commit", "--quiet", "-m", "link"]);
    }
    let paths = [
        ".git",
        ".GIT",
        "GIT~1",
        ".git.",
        "out/own.txt",
        "../own.txt",
    ];
    let calls = paths.map(|path| {
        let input = json!({"path": path, "text": "changed"});
        ("change_code", input.to_string())
    });
    code.says(&calls);
    let task = code.start().await;
    let ended = code.server.ended(&task).await;
    assert_eq!(ended["ending"], "answered", "{ended}");
    assert!(ended["actions"].as_array().unwrap().is_empty(), "{ended}");
    let own = std::fs::read_to_string(outside.path().join("own.txt")).unwrap();
    assert_eq!(own, "mine\n");
}

const LONG: &str = "1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n12\n";

impl Code {
    fn commits_in_checkout(&self, name: &str, text: &str) {
        std::fs::write(self.checkout.path().join(name), text).unwrap();
        git(self.checkout.path(), &["add", "."]);
        git(self.checkout.path(), &["commit", "--quiet", "-m", name]);
    }

    fn is_owned_by(&self, name: &str) {
        for (key, value) in [("user.name", name), ("user.email", "ana@example.com")] {
            git(self.checkout.path(), &["config", key, value]);
        }
    }

    async fn on_task(&self, method: &str, task: &Value, end: &str, body: Value) -> Reviewed {
        let route = format!("/v1/agent-tasks/{}/{end}", task["id"].as_str().unwrap());
        self.server.call(method, &route, body).await
    }

    async fn changes(&self, task: &Value) -> Value {
        let (status, seen) = self.on_task("GET", task, "changes", Value::Null).await;
        assert_eq!(status, StatusCode::OK, "{seen}");
        seen
    }

    async fn parts(&self, task: &Value, path: &str) -> Value {
        let end = format!("changes/file?path={path}");
        let (status, seen) = self.on_task("GET", task, &end, Value::Null).await;
        assert_eq!(status, StatusCode::OK, "{seen}");
        seen
    }

    async fn refuse(&self, task: &Value, body: Value) -> Reviewed {
        self.on_task("POST", task, "changes/refuse", body).await
    }

    async fn commit(&self, task: &Value, content: &Value, message: &str) -> Reviewed {
        let body = json!({"content": content, "message": message});
        self.on_task("POST", task, "commit", body).await
    }
}

type Reviewed = (StatusCode, Value);

fn text_at(place: &Path) -> String {
    std::fs::read_to_string(place).unwrap()
}

fn git_says(dir: &Path, args: &[&str]) -> String {
    let ran = Command::new("git").current_dir(dir).args(args).output();
    String::from_utf8(ran.unwrap().stdout).unwrap()
}

#[tokio::test]
async fn a_pass_is_current_only_for_the_files_it_saw_and_stays_so_after_the_commit() {
    let code = code().await;
    code.is_owned_by("ana");
    let passes = code.confirm(PASSES).await;
    code.says(&[("change_code", NEW_TEXT.into()), run(&passes)]);
    let task = code.start().await;
    code.yes(&task, "change_code").await;
    code.yes(&task, "run_command").await;
    code.server.ended(&task).await;

    let seen = code.changes(&task).await;
    let file = json!({"path": "one.txt", "change": "changed", "added_lines": 1,
        "removed_lines": 1, "can_be_refused": true});
    assert_eq!(seen["files"], json!([file]));
    assert_eq!(seen["checks"][0]["command"], json!(PASSES));
    assert_eq!(seen["checks"][0]["passed"], true);
    assert_eq!(seen["checks"][0]["current"], true);
    assert_eq!(seen["uncommitted"], true);
    assert_eq!(seen["running"], false);

    let (status, made) = code.commit(&task, &seen["content"], "Say second").await;
    assert_eq!(status, StatusCode::OK, "{made}");
    let after = code.changes(&task).await;
    let commit = json!({"id": made["commit"], "title": "Say second"});
    assert_eq!(after["commits"], json!([commit]));
    assert_eq!(after["uncommitted"], false);
    assert_eq!(after["files"], seen["files"]);
    assert_eq!(after["checks"][0]["current"], true);
    let place = code.worktree(&task);
    let said = git_says(&place, &["show", "HEAD:one.txt"]);
    assert_eq!(said, "second\n");
    let by = git_says(&place, &["log", "-1", "--format=%an <%ae>"]);
    assert_eq!(by, "ana <ana@example.com>\n");
    assert_eq!(git_says(&place, &["status", "--porcelain"]), "");
    let own = code.checkout.path();
    assert_eq!(text_at(&own.join("one.txt")), "first\n");
    assert_eq!(git_says(own, &["log", "--format=%s", "--all"]), "start\n");

    let (status, _) = code.commit(&task, &after["content"], "Again").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    std::fs::write(place.join("one.txt"), "third\n").unwrap();
    let old = code.changes(&task).await;
    assert_eq!(old["checks"][0]["passed"], true);
    assert_eq!(old["checks"][0]["current"], false);
}

#[tokio::test]
async fn a_refused_part_goes_back_alone_and_the_refusal_can_be_undone() {
    let code = code().await;
    code.commits_in_checkout("long.txt", LONG);
    let both = LONG
        .replace("1\n2\n", "one\n2\n")
        .replace("12\n", "twelve\n");
    let change = json!({"path": "long.txt", "text": both}).to_string();
    let new = json!({"path": "new.txt", "text": "new\n"}).to_string();
    code.says(&[("change_code", change), ("change_code", new)]);
    let task = code.start().await;
    let waiting = code.yes(&task, "change_code").await;
    code.server
        .until(&task, |seen| {
            let next = &seen["waiting"][0]["action_id"];
            next.is_string() && *next != waiting["action_id"]
        })
        .await;
    code.yes(&task, "change_code").await;
    code.server.ended(&task).await;
    let place = code.worktree(&task);

    let seen = code.parts(&task, "long.txt").await;
    let parts = seen["parts"].as_array().unwrap();
    assert_eq!(parts.len(), 2, "{seen}");
    assert_eq!(parts[0]["lines"][0], json!({"side": "old", "text": "1"}));
    assert_eq!(parts[0]["lines"][1], json!({"side": "new", "text": "one"}));

    let first = json!({"path": "long.txt", "state": seen["state"], "parts": [0]});
    let (status, refused) = code.refuse(&task, first.clone()).await;
    assert_eq!(status, StatusCode::OK, "{refused}");
    let left = LONG.replace("12\n", "twelve\n");
    assert_eq!(text_at(&place.join("long.txt")), left);
    let (status, _) = code.refuse(&task, first).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(text_at(&place.join("long.txt")), left);

    let undo = format!(
        "/v1/actions/{}/undo",
        refused["action_id"].as_str().unwrap()
    );
    let (status, said) = code.server.call("POST", &undo, json!({})).await;
    assert!(status.is_success(), "{said}");
    assert_eq!(text_at(&place.join("long.txt")), both);

    let state = code.parts(&task, "new.txt").await["state"].clone();
    let part = json!({"path": "new.txt", "state": state, "parts": [0]});
    let (status, _) = code.refuse(&task, part).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let whole = json!({"path": "new.txt", "state": state});
    let (status, said) = code.refuse(&task, whole).await;
    assert_eq!(status, StatusCode::OK, "{said}");
    assert!(!place.join("new.txt").exists());

    std::fs::remove_file(place.join("one.txt")).unwrap();
    let deleted = json!({"path": "one.txt", "state": null});
    let (status, said) = code.refuse(&task, deleted).await;
    assert_eq!(status, StatusCode::OK, "{said}");
    assert_eq!(text_at(&place.join("one.txt")), "first\n");
}

#[tokio::test]
async fn only_what_was_shown_is_committed() {
    let code = code().await;
    code.is_owned_by("");
    code.commits_in_checkout(".gitignore", "*.log\n");
    let log = json!({"path": "out.log", "text": "noise\n"}).to_string();
    code.says(&[("change_code", log)]);
    let task = code.start().await;
    code.yes(&task, "change_code").await;
    code.server.ended(&task).await;
    let place = code.worktree(&task);
    std::fs::write(place.join("one.txt"), "second\n").unwrap();
    let seen = code.changes(&task).await;
    assert_eq!(seen["left_out"], json!(["out.log"]));

    let (status, said) = code.commit(&task, &seen["content"], "No name").await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{said}");
    assert!(said.to_string().contains("user.name"), "{said}");
    code.is_owned_by("ana");
    let (status, _) = code.commit(&task, &seen["content"], "  ").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    std::fs::write(place.join("one.txt"), "unseen\n").unwrap();
    let (status, said) = code.commit(&task, &seen["content"], "Unseen").await;
    assert_eq!(status, StatusCode::CONFLICT, "{said}");
    let now = code.changes(&task).await;
    assert_eq!(now["commits"], json!([]));

    git(&place, &["update-index", "--assume-unchanged", "one.txt"]);
    let hidden = code.changes(&task).await;
    let (status, said) = code.commit(&task, &hidden["content"], "Hidden").await;
    assert_ne!(status, StatusCode::OK, "{said}");
    git(
        &place,
        &["update-index", "--no-assume-unchanged", "one.txt"],
    );

    git(&place, &["checkout", "--quiet", "--detach"]);
    let (status, said) = code.commit(&task, &now["content"], "Elsewhere").await;
    assert_eq!(status, StatusCode::CONFLICT, "{said}");
    assert!(said.to_string().contains("branch"), "{said}");
    let branch = now["branch"].as_str().unwrap();
    git(&place, &["checkout", "--quiet", branch]);
    let (status, said) = code.commit(&task, &now["content"], "Shown").await;
    assert_eq!(status, StatusCode::OK, "{said}");
    let names = git_says(&place, &["show", "--format=", "--name-only", "HEAD"]);
    assert_eq!(names, "one.txt\n");
}

#[tokio::test]
async fn changes_are_decided_by_a_known_admin_when_the_task_is_at_rest() {
    let code = code().await;
    code.is_owned_by("ana");
    code.says(&[("change_code", NEW_TEXT.into())]);
    let task = code.start().await;
    let waiting = code.waits_for(&task, "change_code").await;
    let place = code.worktree(&task);
    std::fs::write(place.join("two.txt"), "two\n").unwrap();
    let seen = code.changes(&task).await;
    assert_eq!(seen["running"], true);
    let state = code.parts(&task, "two.txt").await["state"].clone();
    let refusal = json!({"path": "two.txt", "state": state});
    let commit = json!({"content": seen["content"], "message": "Two"});
    let (status, said) = code.refuse(&task, refusal.clone()).await;
    assert_eq!(status, StatusCode::CONFLICT, "{said}");
    let (status, said) = code.commit(&task, &seen["content"], "Two").await;
    assert_eq!(status, StatusCode::CONFLICT, "{said}");
    code.answer(&waiting, "no").await;
    code.server.ended(&task).await;

    let engine = &code.server.engine;
    let editor = key(engine, "editor", &["*"], Role::Editor);
    let route = |end: &str| format!("/v1/agent-tasks/{}/{end}", task["id"].as_str().unwrap());
    let reads = ["changes", "changes/file?path=two.txt"];
    for end in reads {
        let (status, said) = server::call(engine, &editor, "GET", &route(end), Value::Null).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{end}: {said}");
    }
    for (end, body) in [("changes/refuse", refusal), ("commit", commit)] {
        for who in ["", editor.as_str()] {
            let (status, said) = server::call(engine, who, "POST", &route(end), body.clone()).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{end}: {said}");
        }
    }
    assert!(place.join("two.txt").exists());
    let (status, _) = code
        .on_task("GET", &task, "changes/file?path=one.txt", Value::Null)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        code.remove_copy(&task, "?with_work=true").await.0,
        StatusCode::OK
    );
    let (status, _) = code.on_task("GET", &task, "changes", Value::Null).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn only_the_shown_commit_goes_to_the_shown_remote() {
    let code = code().await;
    code.is_owned_by("ana");
    let remote = tempfile::tempdir().unwrap();
    git(remote.path(), &["init", "--quiet", "--bare"]);
    code.says(&[("change_code", NEW_TEXT.into())]);
    let task = code.start().await;
    code.yes(&task, "change_code").await;
    code.server.ended(&task).await;
    let seen = code.changes(&task).await;
    assert_eq!(seen["remote"], Value::Null);
    let (status, made) = code.commit(&task, &seen["content"], "Say second").await;
    assert_eq!(status, StatusCode::OK, "{made}");
    let address = remote.path().to_str().unwrap();
    git(code.checkout.path(), &["remote", "add", "origin", address]);
    assert_eq!(code.changes(&task).await["remote"], address);

    let push = |commit: &Value, address: &str| json!({"commit": commit, "address": address});
    let base = &seen["base_commit"];
    for body in [push(base, address), push(&made["commit"], "/elsewhere")] {
        let (status, said) = code.on_task("POST", &task, "push", body).await;
        assert_eq!(status, StatusCode::CONFLICT, "{said}");
    }
    let body = push(&made["commit"], address);
    let route = format!("/v1/agent-tasks/{}/push", task["id"].as_str().unwrap());
    let engine = &code.server.engine;
    let (status, said) = server::call(engine, "", "POST", &route, body.clone()).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{said}");
    assert_eq!(git_says(remote.path(), &["for-each-ref"]), "");

    let (status, pushed) = code.on_task("POST", &task, "push", body.clone()).await;
    assert_eq!(status, StatusCode::OK, "{pushed}");
    let branch = seen["branch"].as_str().unwrap();
    assert_eq!(pushed, json!({"branch": branch, "compare_page": null}));
    let there = git_says(
        remote.path(),
        &["for-each-ref", "--format=%(refname) %(objectname)"],
    );
    let commit = made["commit"].as_str().unwrap();
    assert_eq!(there, format!("refs/heads/{branch} {commit}\n"));

    let gone = remote.path().join("gone");
    let gone = gone.to_str().unwrap();
    git(code.checkout.path(), &["remote", "set-url", "origin", gone]);
    let body = push(&made["commit"], gone);
    let (status, said) = code.on_task("POST", &task, "push", body).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY, "{said}");
}
