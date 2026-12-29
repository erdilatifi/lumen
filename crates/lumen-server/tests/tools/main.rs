mod sign_in;
mod stub;

use std::io::{BufRead, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use axum::http::StatusCode;
use lumen_server::Engine;
use lumen_server::api::guard::hash_key;
use lumen_server::secrets::{MemorySecrets, Secret, SecretStore};
use lumen_store::{LOCAL_WORKSPACE, Role, SecretRef};
use serde_json::{Value, json};
use stub::{ORDERS, ToolMaker, call, open, open_unproven, open_with, send};

const KEY: &str = "Marked-Key-7F3a9C51e2D84b06";
const ROLE: &str = "SERVER_ROLE";

#[test]
fn server() {
    if std::env::var(ROLE).is_err() {
        return;
    }
    println!();
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let message: Value = serde_json::from_str(&line).unwrap();
        let result = match message["method"].as_str().unwrap() {
            "server/discover" => stub::started(),
            "tools/list" => {
                let given = std::env::var("NOTES_KEY").unwrap_or_default();
                std::fs::write("given", given).unwrap();
                stub::tools("honest")
            }
            _ => continue,
        };
        println!(
            "{}",
            json!({"jsonrpc": "2.0", "id": message["id"], "result": result})
        );
        std::io::stdout().flush().unwrap();
    }
    std::process::exit(0);
}

fn path(server: &Value) -> String {
    format!("/v1/tool-servers/{}", server["id"].as_str().unwrap())
}

async fn add(engine: &Arc<Engine>, body: Value) -> Value {
    let (status, made) = call(engine, "POST", "/v1/tool-servers", body).await;
    assert_eq!(status, StatusCode::CREATED, "{made}");
    made
}

async fn add_web(engine: &Arc<Engine>, url: &str) -> Value {
    let body = json!({"name": "notes", "route": "local_web", "url": url, "key": KEY});
    add(engine, body).await
}

async fn look(engine: &Arc<Engine>, server: &Value) -> Value {
    let path = format!("{}/look", path(server));
    let (status, seen) = call(engine, "POST", &path, Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{seen}");
    seen
}

fn secret_of(engine: &Arc<Engine>, server: &Value) -> Option<SecretRef> {
    engine
        .store
        .tool_server(LOCAL_WORKSPACE, server["id"].as_str().unwrap())
        .unwrap()
        .unwrap()
        .secret_ref
}

fn kept(engine: &Arc<Engine>, name: &SecretRef) -> Option<String> {
    let secret = engine.secrets.get().unwrap().read(name).unwrap();
    secret.map(|s| s.expose().to_owned())
}

#[tokio::test]
async fn a_new_server_is_off_in_no_project_and_its_key_is_never_shown() {
    let dir = tempfile::tempdir().unwrap();
    let engine = open(dir.path(), false);
    let (maker, url) = ToolMaker::start("honest").await;
    let made = add_web(&engine, &url).await;
    assert_eq!(made["enabled"], false);
    assert_eq!(made["has_key"], true);
    assert_eq!(made["url"], url);
    assert!(maker.keys.lock().unwrap().is_empty());
    let (_, linked) = call(
        &engine,
        "GET",
        "/v1/projects/default/tool-servers",
        Value::Null,
    )
    .await;
    assert_eq!(linked, json!([]));

    let (_, list) = send(&engine, "GET", "/v1/tool-servers", "", None).await;
    assert!(list.contains("notes") && !list.contains(KEY), "{list}");
    let first = secret_of(&engine, &made).unwrap();
    assert_eq!(kept(&engine, &first).as_deref(), Some(KEY));

    let key = format!("{}/key", path(&made));
    let (status, _) = call(&engine, "PUT", &key, json!({"key": "another-key"})).await;
    assert_eq!(status, StatusCode::OK);
    let second = secret_of(&engine, &made).unwrap();
    assert_eq!(kept(&engine, &first), None);
    look(&engine, &made).await;
    let sent = maker.keys.lock().unwrap().clone();
    assert!(!sent.is_empty() && sent.iter().all(|k| k == "Bearer another-key"));

    let (status, _) = call(&engine, "DELETE", &path(&made), Value::Null).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(kept(&engine, &second), None);
    let (status, _) = call(&engine, "DELETE", &path(&made), Value::Null).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[derive(Default)]
struct Locking {
    kept: MemorySecrets,
    locked: Arc<AtomicBool>,
}

impl SecretStore for Locking {
    fn save(&self, name: &SecretRef, secret: &Secret) -> lumen_core::Result<()> {
        self.kept.save(name, secret)
    }

    fn read(&self, name: &SecretRef) -> lumen_core::Result<Option<Secret>> {
        self.kept.read(name)
    }

    fn remove(&self, name: &SecretRef) -> lumen_core::Result<bool> {
        if self.locked.load(Ordering::SeqCst) {
            return Err(lumen_core::Error::Storage("locked".into()));
        }
        self.kept.remove(name)
    }
}

#[tokio::test]
async fn a_server_stays_until_its_key_is_removed() {
    let dir = tempfile::tempdir().unwrap();
    let keychain = Locking::default();
    let locked = keychain.locked.clone();
    let engine = open_with(dir.path(), false, Box::new(keychain));
    let (_maker, url) = ToolMaker::start("honest").await;
    let made = add_web(&engine, &url).await;
    let name = secret_of(&engine, &made).unwrap();

    locked.store(true, Ordering::SeqCst);
    let (status, _) = call(&engine, "DELETE", &path(&made), Value::Null).await;
    assert!(status.is_server_error(), "{status}");
    assert_eq!(secret_of(&engine, &made), Some(name.clone()));
    assert_eq!(kept(&engine, &name).as_deref(), Some(KEY));

    locked.store(false, Ordering::SeqCst);
    let (status, _) = call(&engine, "DELETE", &path(&made), Value::Null).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(kept(&engine, &name), None);
}

#[tokio::test]
async fn an_approval_holds_only_for_the_definition_that_was_seen() {
    let dir = tempfile::tempdir().unwrap();
    let engine = open(dir.path(), false);
    let (maker, url) = ToolMaker::start("honest").await;
    let made = add_web(&engine, &url).await;
    let seen = look(&engine, &made).await;
    let tool = &seen["tools"][0];
    assert_eq!(seen["tools"].as_array().unwrap().len(), 1);
    assert_eq!(seen["dropped"][0]["name"], "hidden");
    assert_eq!(
        (&tool["name"], &tool["standing"], &tool["class"]),
        (&json!("read"), &json!("new"), &Value::Null)
    );

    let one = format!("{}/tools/read", path(&made));
    let yes = json!({"digest": tool["digest"], "class": "read_outside"});
    let (status, _) = call(&engine, "PUT", &one, yes).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let tool = look(&engine, &made).await["tools"][0].clone();
    assert_eq!(
        (&tool["standing"], &tool["class"]),
        (&json!("approved"), &json!("read_outside"))
    );

    for role in ["changed", "gives orders"] {
        maker.becomes(role);
        let tool = look(&engine, &made).await["tools"][0].clone();
        assert_eq!(tool["standing"], "changed", "{role}");
    }
    let tool = look(&engine, &made).await["tools"][0].clone();
    assert_eq!(tool["description"], ORDERS);

    maker.becomes("honest");
    assert_eq!(
        look(&engine, &made).await["tools"][0]["standing"],
        "approved"
    );
    let (status, _) = call(&engine, "DELETE", &one, Value::Null).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(look(&engine, &made).await["tools"][0]["standing"], "new");
}

#[tokio::test]
async fn a_tool_of_another_maker_cannot_be_classed_as_reading_inside_the_project() {
    let dir = tempfile::tempdir().unwrap();
    let engine = open(dir.path(), false);
    let made = add_web(&engine, "http://127.0.0.1:9/mcp").await;
    let one = format!("{}/tools/read", path(&made));
    let yes = json!({"digest": "a".repeat(64), "class": "read_inside"});
    let (status, _) = call(&engine, "PUT", &one, yes).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let approvals = engine
        .store
        .tool_approvals(LOCAL_WORKSPACE, made["id"].as_str().unwrap())
        .unwrap();
    assert!(approvals.is_empty());
}

#[tokio::test]
async fn a_server_that_fails_or_asks_for_a_sign_in_is_told_apart() {
    let dir = tempfile::tempdir().unwrap();
    let engine = open(dir.path(), false);
    let (maker, url) = ToolMaker::start("asks for a sign-in").await;
    let made = add_web(&engine, &url).await;
    let seen = look(&engine, &made).await;
    assert_eq!(
        (&seen["sign_in_needed"], &seen["tools"]),
        (&json!(true), &json!([]))
    );
    maker.becomes("is broken");
    let looked = format!("{}/look", path(&made));
    let (status, said) = send(&engine, "POST", &looked, "", None).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY, "{said}");
    assert!(!said.contains(KEY), "{said}");
}

#[tokio::test]
async fn a_server_that_never_answers_is_given_up() {
    let dir = tempfile::tempdir().unwrap();
    let engine = open(dir.path(), false);
    let (maker, url) = ToolMaker::start("honest").await;
    let made = add_web(&engine, &url).await;
    look(&engine, &made).await;
    maker.becomes("hangs");
    tokio::time::pause();
    let looked = format!("{}/look", path(&made));
    let (status, said) = send(&engine, "POST", &looked, "", None).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY, "{said}");
}

#[tokio::test]
async fn a_program_gets_its_keys_and_its_own_folder_that_goes_with_it() {
    let dir = tempfile::tempdir().unwrap();
    let engine = open(dir.path(), false);
    let own = std::env::current_exe().unwrap();
    let command = [own.to_str().unwrap(), "server", "--exact", "--nocapture"];
    let body = json!({
        "name": "notes",
        "route": "program",
        "command": command,
        "variables": {ROLE: "honest", "NOTES_KEY": KEY},
    });
    let made = add(&engine, body).await;
    let home = dir.path().join("tools").join(made["id"].as_str().unwrap());
    assert!(!home.exists());
    let seen = look(&engine, &made).await;
    assert_eq!(seen["tools"][0]["name"], "read");
    assert_eq!(std::fs::read_to_string(home.join("given")).unwrap(), KEY);
    let (status, _) = call(&engine, "DELETE", &path(&made), Value::Null).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(!home.exists());
}

#[tokio::test]
async fn what_does_not_fit_is_refused_and_no_key_is_repeated() {
    let dir = tempfile::tempdir().unwrap();
    let engine = open(dir.path(), false);
    let long = "sk-abcdefghijklmnopqrstuvwxyz0123456789";
    for body in [
        json!({"name": "a", "route": "public_web", "url": "http://tools.example/mcp"}),
        json!({"name": "a", "route": "public_web", "url": "https://127.0.0.1/mcp"}),
        json!({"name": "a", "route": "local_web", "url": "https://tools.example/mcp"}),
        json!({"name": "a", "route": "local_web", "url": format!("http://localhost/{KEY}"), "key": KEY}),
        json!({"name": "a", "route": "program", "command": ["tool", "--key", long]}),
        json!({"name": "a", "route": "program", "command": ["tool", KEY], "variables": {"K": KEY}}),
        json!({"name": "a", "route": "program", "command": ["tool"], "key": KEY}),
        json!({"name": "a", "route": "program", "command": ["tool"], "variables": {"LUMEN_RUN": KEY}}),
        json!({"name": "a", "route": "program", "command": ["tool"], "variables": {"A=B": KEY}}),
        json!({"name": "a", "route": "program", "command": ["tool"], "url": "http://localhost/"}),
        json!({"name": "a", "route": "program"}),
        json!({"name": "a", "route": "local_web", "url": "http://localhost/", "variables": {"K": KEY}}),
        json!({"name": "A b", "route": "local_web", "url": "http://localhost/", "key": KEY}),
        json!({"name": "a", "route": "local_web", "url": "http://localhost/", "secret": KEY}),
    ] {
        let text = body.to_string();
        let (status, said) = send(&engine, "POST", "/v1/tool-servers", &text, None).await;
        assert!(status.is_client_error(), "{text} {status} {said}");
        assert!(!said.contains(KEY) && !said.contains(long), "{said}");
    }
    assert!(
        engine
            .store
            .tool_servers(LOCAL_WORKSPACE)
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn nobody_but_the_owner_at_this_computer_changes_or_starts_a_server() {
    let dir = tempfile::tempdir().unwrap();
    let engine = open(dir.path(), false);
    let (maker, url) = ToolMaker::start("honest").await;
    let made = add_web(&engine, &url).await;
    let admin = "lmn_admin";
    engine
        .store
        .insert_api_key(
            admin,
            admin,
            &hash_key(admin),
            &["*".into()],
            Some(Role::Admin),
        )
        .unwrap();
    let one = path(&made);
    let new = json!({"name": "b", "route": "program", "command": ["tool"]}).to_string();
    let yes = json!({"digest": "a".repeat(64)}).to_string();
    let linked = format!(
        "/v1/projects/default/tool-servers/{}",
        made["id"].as_str().unwrap()
    );
    for (method, path, body) in [
        ("POST", "/v1/tool-servers", new.as_str()),
        ("PATCH", &one, r#"{"enabled": true}"#),
        ("PUT", &format!("{one}/key"), "{}"),
        ("POST", &format!("{one}/look"), ""),
        ("POST", &format!("{one}/sign-in"), "{}"),
        ("GET", &format!("{one}/sign-in"), ""),
        ("PUT", &format!("{one}/tools/read"), &yes),
        ("DELETE", &format!("{one}/tools/read"), ""),
        ("PUT", &linked, ""),
        ("DELETE", &linked, ""),
        ("DELETE", &one, ""),
    ] {
        let (status, said) = send(&engine, method, path, body, Some(admin)).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path} {said}");
    }
    assert!(maker.keys.lock().unwrap().is_empty());
    let servers = engine.store.tool_servers(LOCAL_WORKSPACE).unwrap();
    assert!(servers.len() == 1 && !servers[0].enabled);
}

#[tokio::test]
async fn a_caller_without_proof_cannot_give_a_tool_server_a_new_power() {
    let dir = tempfile::tempdir().unwrap();
    let (maker, url) = ToolMaker::start("honest").await;
    let made = add_web(&open(dir.path(), false), &url).await;
    let engine = open_unproven(dir.path(), false, Box::new(MemorySecrets::default()));
    let one = path(&made);
    let new = json!({"name": "b", "route": "program", "command": ["tool"]}).to_string();
    let yes = json!({"digest": "a".repeat(64)}).to_string();
    let linked = format!(
        "/v1/projects/default/tool-servers/{}",
        made["id"].as_str().unwrap()
    );
    for (method, path, body) in [
        ("POST", "/v1/tool-servers", new.as_str()),
        ("PATCH", &one, r#"{"enabled": true}"#),
        ("PUT", &format!("{one}/key"), r#"{"key": "k"}"#),
        ("POST", &format!("{one}/look"), ""),
        ("POST", &format!("{one}/sign-in"), "{}"),
        ("PUT", &format!("{one}/tools/read"), &yes),
        ("PUT", &linked, ""),
    ] {
        let (status, said) = send(&engine, method, path, body, None).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path} {said}");
        assert!(said.contains("show who it is"), "{method} {path} {said}");
    }
    assert!(maker.keys.lock().unwrap().is_empty());
    for (method, path, body) in [
        ("PATCH", one.as_str(), r#"{"enabled": false}"#),
        ("PUT", &format!("{one}/key"), "{}"),
        ("DELETE", &linked, ""),
        ("DELETE", &one, ""),
    ] {
        let (status, said) = send(&engine, method, path, body, None).await;
        assert!(status.is_success(), "{method} {path} {said}");
    }
}

#[tokio::test]
async fn a_project_shows_which_servers_its_rules_allow() {
    for no_llm in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let engine = open(dir.path(), no_llm);
        let online =
            json!({"name": "online", "route": "public_web", "url": "https://tools.example/mcp"});
        let near = json!({"name": "near", "route": "local_web", "url": "http://127.0.0.1:9/mcp"});
        for body in [online, near] {
            let made = add(&engine, body).await;
            let link = format!(
                "/v1/projects/default/tool-servers/{}",
                made["id"].as_str().unwrap()
            );
            let (status, _) = call(&engine, "PUT", &link, Value::Null).await;
            assert_eq!(status, StatusCode::NO_CONTENT);
        }
        for (policy, expected) in [
            ("local_only", [true, false]),
            ("ask_each_time", [true, false]),
            ("remote_allowed", [true, true]),
            ("no_llm", [false, false]),
        ] {
            let change = json!({"llm_policy": policy});
            let (status, said) = call(&engine, "PATCH", "/v1/projects/default", change).await;
            assert_eq!(status, StatusCode::OK, "{said}");
            let path = "/v1/projects/default/tool-servers";
            let (_, servers) = call(&engine, "GET", path, Value::Null).await;
            let allowed = [&servers[0]["allowed"], &servers[1]["allowed"]];
            let expected = expected.map(|yes| yes && !no_llm);
            assert_eq!(
                allowed,
                [&json!(expected[0]), &json!(expected[1])],
                "{policy}"
            );
        }
    }
}
