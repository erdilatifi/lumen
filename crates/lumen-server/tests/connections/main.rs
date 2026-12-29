mod key_leak;
mod stub;

use std::sync::Arc;
use std::sync::atomic::Ordering;

use axum::http::StatusCode;
use lumen_core::types::LlmPolicy;
use lumen_server::Engine;
use lumen_server::api::guard::{StartSecret, hash_key};
use lumen_store::{LOCAL_WORKSPACE, Role};
use serde_json::{Value, json};
use stub::{KEY, Keychain, Model, SENTENCE, ask, call, event, fill, open, provider, send};
use tokio::sync::{Notify, Semaphore};

const ONLINE: &str = "https://api.example.com/v1";

async fn connect(engine: &Arc<Engine>, url: &str, key: Option<&str>) -> Value {
    let body = json!({"provider": "mine", "base_url": url, "model": "m1", "key": key});
    let (status, made) = call(engine, "POST", "/v1/connections", body).await;
    assert_eq!(status, StatusCode::CREATED, "{made}");
    made
}

fn path(connection: &Value) -> String {
    format!("/v1/connections/{}", connection["id"].as_str().unwrap())
}

fn generator(events: &[Value]) -> &str {
    event(events, "done").unwrap()["generator"]
        .as_str()
        .unwrap()
}

#[tokio::test]
async fn a_connection_is_added_changed_and_removed_while_lumen_runs() {
    let dir = tempfile::tempdir().unwrap();
    let (configured, connected) = (Model::default(), Model::default());
    let keychain = Keychain::default();
    let yaml = provider("yaml", &configured.start().await);
    let engine = open(dir.path(), vec![yaml], &keychain, |_| {});
    fill(&engine, LlmPolicy::LocalOnly).await;
    assert_eq!(generator(&ask(&engine, None).await), "yaml/m");

    let made = connect(&engine, &connected.start().await, Some(KEY)).await;
    assert_eq!(made["status"], "working");
    assert_eq!(made["label"], "mine");
    assert_eq!(made["model"], "m1");
    assert_eq!(made["capabilities"]["text"], "works");
    assert_eq!(made["capabilities"]["streaming"], "works");
    assert_eq!(made["capabilities"]["tools"], "does_not_work");
    assert_eq!(made["problem"], Value::Null);
    let saved = engine.store.connections(LOCAL_WORKSPACE).unwrap();
    assert_eq!(saved[0].capabilities, made["capabilities"]);
    assert_eq!(generator(&ask(&engine, None).await), "mine/m1");
    assert_eq!(generator(&ask(&engine, Some("yaml")).await), "yaml/m");

    let change = json!({"label": "Work", "model": "m2"});
    let (status, changed) = call(&engine, "PATCH", &path(&made), change).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        (&changed["label"], &changed["model"]),
        (&json!("Work"), &json!("m2"))
    );
    assert_eq!(changed["status"], "working");
    assert_eq!(generator(&ask(&engine, None).await), "mine/m2");

    let (status, removed) = call(&engine, "DELETE", &path(&made), Value::Null).await;
    assert_eq!((status, &removed["notice"]), (StatusCode::OK, &Value::Null));
    assert!(keychain.kept.lock().unwrap().is_empty());
    assert_eq!(generator(&ask(&engine, None).await), "yaml/m");
    let (_, list) = call(&engine, "GET", "/v1/connections", Value::Null).await;
    assert_eq!(list, json!([]));
    let (status, _) = call(&engine, "DELETE", &path(&made), Value::Null).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_wrong_key_gives_a_plain_sentence_and_the_model_is_not_used() {
    let dir = tempfile::tempdir().unwrap();
    let (configured, connected) = (Model::default(), Model::default());
    let keychain = Keychain::default();
    let yaml = provider("yaml", &configured.start().await);
    let engine = open(dir.path(), vec![yaml], &keychain, |_| {});
    fill(&engine, LlmPolicy::LocalOnly).await;
    let made = connect(&engine, &connected.start().await, Some("wrong")).await;
    let sentence =
        "The provider did not accept this key. Check that it is complete and still active.";
    assert_eq!(made["status"], "failed");
    assert_eq!(made["problem"], sentence);
    assert_eq!(generator(&ask(&engine, None).await), "yaml/m");

    let (_, fixed) = call(&engine, "PATCH", &path(&made), json!({"key": KEY})).await;
    assert_eq!(
        (&fixed["status"], &fixed["problem"]),
        (&json!("working"), &Value::Null)
    );
    assert_eq!(fixed["model"], "m1");
    let kept = keychain.kept.lock().unwrap().clone();
    assert_eq!(kept.values().map(|k| k.expose()).collect::<Vec<_>>(), [KEY]);
    assert_eq!(generator(&ask(&engine, None).await), "mine/m1");
}

#[tokio::test]
async fn an_answer_ends_normally_when_its_connection_is_changed_or_removed() {
    for method in ["DELETE", "PATCH"] {
        let dir = tempfile::tempdir().unwrap();
        let gate = Arc::new(Notify::new());
        let model = Model {
            waits: Some(gate.clone()),
            ..Model::default()
        };
        let engine = open(dir.path(), vec![], &Keychain::default(), |_| {});
        fill(&engine, LlmPolicy::LocalOnly).await;
        let made = connect(&engine, &model.start().await, Some(KEY)).await;
        let before = model.count();
        let running = tokio::spawn({
            let engine = engine.clone();
            async move { ask(&engine, None).await }
        });
        model.asked_after(before).await;
        let change = json!({"model": "m2"});
        let (status, _) = call(&engine, method, &path(&made), change).await;
        assert_eq!(status, StatusCode::OK);
        gate.notify_one();
        let events = running.await.unwrap();
        let done = event(&events, "done").unwrap();
        assert_eq!(done["answer"], SENTENCE, "{method}");
        assert_eq!(done["generator"], "mine/m1");
        assert_eq!(done["status"], "verified", "{done}");
        assert_eq!(event(&events, "error"), None);
        assert_eq!(event(&events, "model_failed"), None);
    }
}

#[tokio::test]
async fn a_failed_model_is_explained_and_the_next_one_is_offered_but_not_asked() {
    let dir = tempfile::tempdir().unwrap();
    let next = Model::default();
    let broken = Model {
        breaks: true,
        ..Model::default()
    };
    let yaml = provider("yaml", &next.start().await);
    let engine = open(dir.path(), vec![yaml], &Keychain::default(), |_| {});
    fill(&engine, LlmPolicy::LocalOnly).await;
    let made = connect(&engine, &broken.start().await, Some(KEY)).await;
    assert_eq!(made["status"], "working");
    let events = ask(&engine, None).await;
    let failed = event(&events, "model_failed").unwrap();
    let said = failed["message"].as_str().unwrap();
    assert!(
        said.contains("mine: This key is not allowed to use this model."),
        "{said}"
    );
    let offer = json!({"provider": "yaml", "name": "yaml", "model": "m", "local": true});
    assert_eq!(failed["next"], offer);
    assert!(generator(&events).starts_with("extractive"));
    assert_eq!(next.count(), 0);
}

#[tokio::test]
async fn a_local_only_project_is_never_offered_an_online_model() {
    let dir = tempfile::tempdir().unwrap();
    let broken = Model {
        breaks: true,
        ..Model::default()
    };
    let online = provider("online", ONLINE);
    let engine = open(dir.path(), vec![online], &Keychain::default(), |_| {});
    fill(&engine, LlmPolicy::LocalOnly).await;
    let made = connect(&engine, &broken.start().await, None).await;
    let events = ask(&engine, None).await;
    let failed = event(&events, "model_failed").unwrap();
    assert_eq!(failed["next"], Value::Null);

    let offered = async || {
        let (status, list) = call(&engine, "GET", "/v1/projects/default/models", Value::Null).await;
        assert_eq!(status, StatusCode::OK);
        let names: Vec<_> = list
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["provider"].clone())
            .collect();
        names
    };
    assert_eq!(offered().await, [made["id"].clone()]);
    for (policy, expected) in [
        (LlmPolicy::AskEachTime, vec![made["id"].clone()]),
        (
            LlmPolicy::RemoteAllowed,
            vec![made["id"].clone(), json!("online")],
        ),
    ] {
        let change = lumen_store::ProjectChange {
            llm_policy: Some(policy),
            ..Default::default()
        };
        engine
            .store
            .update_project(LOCAL_WORKSPACE, "default", &change)
            .unwrap();
        assert_eq!(offered().await, expected, "{policy:?}");
    }
    let (status, _) = call(&engine, "GET", "/v1/projects/none/models", Value::Null).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn saved_connections_work_again_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let keychain = Keychain::default();
    let url = Model::default().start().await;
    let engine = open(dir.path(), vec![], &keychain, |_| {});
    fill(&engine, LlmPolicy::LocalOnly).await;
    connect(&engine, &url, Some(KEY)).await;
    drop(engine);

    let engine = open(dir.path(), vec![], &keychain, |_| {});
    engine.load_connections().await.unwrap();
    assert_eq!(generator(&ask(&engine, None).await), "mine/m1");
    drop(engine);

    let engine = open(dir.path(), vec![], &Keychain::default(), |_| {});
    engine.load_connections().await.unwrap();
    let (_, list) = call(&engine, "GET", "/v1/connections", Value::Null).await;
    let problem = list[0]["problem"].as_str().unwrap();
    assert!(problem.contains("Enter its key again"), "{problem}");
    let test = format!("{}/test", path(&list[0]));
    let (status, _) = call(&engine, "POST", &test, Value::Null).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn an_address_inside_a_network_is_refused_and_nothing_is_saved() {
    let dir = tempfile::tempdir().unwrap();
    let keychain = Keychain::default();
    let engine = open(dir.path(), vec![], &keychain, |_| {});
    for url in [
        "https://169.254.169.254/v1",
        "https://10.0.0.5/v1",
        "https://192.168.1.20/v1",
        "https://[fd00::1]/v1",
        "https://[::ffff:127.0.0.1]/v1",
        "https://0.0.0.0/v1",
        "http://192.168.1.20:11434/v1",
        "http://api.example.com/v1",
        "file:///etc/passwd",
        "https://user:word@api.example.com/v1",
    ] {
        let body = json!({"provider": "mine", "base_url": url, "model": "m", "key": KEY});
        let (status, problem) = call(&engine, "POST", "/v1/connections", body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{url}: {problem}");
    }
    assert!(
        engine
            .store
            .connections(LOCAL_WORKSPACE)
            .unwrap()
            .is_empty()
    );
    assert!(keychain.kept.lock().unwrap().is_empty());
}

#[tokio::test]
async fn only_the_owner_manages_connections_and_reaches_this_computer() {
    let dir = tempfile::tempdir().unwrap();
    let engine = open(dir.path(), vec![], &Keychain::default(), |_| {});
    let model = Model::default();
    let url = model.start().await;
    let made = connect(&engine, &url, None).await;
    let asked = model.count();
    for (token, groups, role) in [
        ("lmn_reader", "*", Role::Reader),
        ("lmn_editor", "*", Role::Editor),
        ("lmn_team", "team", Role::Admin),
        ("lmn_admin", "*", Role::Admin),
    ] {
        engine
            .store
            .insert_api_key(token, token, &hash_key(token), &[groups.into()], Some(role))
            .unwrap();
    }
    let one = path(&made);
    let test = format!("{one}/test");
    let new = json!({"provider": "mine", "base_url": url, "model": "m"}).to_string();
    for token in ["lmn_reader", "lmn_editor", "lmn_team"] {
        for (method, path, body) in [
            ("GET", "/v1/connections", ""),
            ("POST", "/v1/connections", new.as_str()),
            ("PATCH", &one, r#"{"label": "x"}"#),
            ("DELETE", &one, ""),
            ("POST", &test, ""),
            ("GET", "/v1/projects/default/models", ""),
        ] {
            let (status, said) = send(&engine, method, path, body, Some(token)).await;
            assert_eq!(
                status,
                StatusCode::FORBIDDEN,
                "{token} {method} {path}: {said}"
            );
        }
    }
    let admin = send(&engine, "POST", "/v1/connections", &new, Some("lmn_admin")).await;
    assert_eq!(admin.0, StatusCode::FORBIDDEN, "{}", admin.1);
    assert_eq!(model.count(), asked);
    let settings = send(&engine, "GET", "/v1/settings", "", Some("lmn_reader")).await;
    assert!(!settings.1.contains(&url), "{}", settings.1);

    let word = "s".repeat(40);
    let secret = StartSecret::new(&word).unwrap();
    assert!(engine.start_secret.set(secret).is_ok());
    let owner = send(&engine, "POST", "/v1/connections", &new, Some(&word)).await;
    assert_eq!(owner.0, StatusCode::CREATED, "{}", owner.1);
}

#[tokio::test]
async fn without_a_language_model_nothing_is_connected_or_asked() {
    let dir = tempfile::tempdir().unwrap();
    let model = Model::default();
    let engine = open(dir.path(), vec![], &Keychain::default(), |c| {
        c.no_llm = true
    });
    let body = json!({"provider": "mine", "base_url": model.start().await, "model": "m"});
    let (status, _) = call(&engine, "POST", "/v1/connections", body).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(model.count(), 0);
    assert!(
        engine
            .store
            .connections(LOCAL_WORKSPACE)
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn a_connection_needs_what_its_provider_needs() {
    let dir = tempfile::tempdir().unwrap();
    let mut hosted = provider("hosted", ONLINE);
    hosted.api_key_env = Some("LUMEN_TEST_UNSET_KEY".into());
    let engine = open(dir.path(), vec![hosted], &Keychain::default(), |_| {});
    for (body, needs) in [
        (json!({"provider": "hosted"}), "needs a key"),
        (
            json!({"provider": "mine", "key": "k"}),
            "an address and a model",
        ),
        (
            json!({"provider": "mine", "base_url": ONLINE, "model": "m"}),
            "needs a key",
        ),
    ] {
        let (status, problem) = call(&engine, "POST", "/v1/connections", body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let detail = problem["detail"].as_str().unwrap();
        assert!(detail.contains(needs), "{detail}");
    }
}

#[tokio::test]
async fn a_key_too_long_for_the_keychain_is_refused_and_nothing_is_saved() {
    let dir = tempfile::tempdir().unwrap();
    let keychain = Keychain {
        longest: Some(2560),
        ..Keychain::default()
    };
    let engine = open(dir.path(), vec![], &keychain, |_| {});
    let url = Model::default().start().await;
    let body = json!({"provider": "mine", "base_url": url, "model": "m", "key": "k".repeat(2561)});
    let (status, problem) = call(&engine, "POST", "/v1/connections", body).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(problem["detail"].as_str().unwrap().contains("too long"));
    assert!(
        engine
            .store
            .connections(LOCAL_WORKSPACE)
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn the_keychain_is_never_used_on_an_async_thread() {
    let dir = tempfile::tempdir().unwrap();
    let keychain = Keychain::default();
    let engine = open(dir.path(), vec![], &keychain, |_| {});
    let made = connect(&engine, &Model::default().start().await, Some(KEY)).await;
    call(
        &engine,
        "PATCH",
        &path(&made),
        json!({"key": KEY, "label": "x"}),
    )
    .await;
    engine.load_connections().await.unwrap();
    call(&engine, "DELETE", &path(&made), Value::Null).await;
    let used_on = keychain.used_on.lock().unwrap();
    assert!(used_on.len() > 5);
    assert!(!used_on.contains(&std::thread::current().id()));
}

#[tokio::test]
async fn text_that_looks_like_a_key_is_refused_even_when_it_is_not_the_saved_one() {
    let dir = tempfile::tempdir().unwrap();
    let engine = open(dir.path(), vec![], &Keychain::default(), |_| {});
    let url = Model::default().start().await;
    let made = connect(&engine, &url, Some(KEY)).await;
    for start in ["sk-", "sk_", "gsk_", "xai-", "AIza", "AQ.", "lmn_"] {
        let other = format!("{start}{}", "7f3a9c51".repeat(3));
        for (field, value) in [
            ("label", format!("work ({other})")),
            ("provider", other.clone()),
            ("model", other.clone()),
            ("base_url", format!("https://api.example.com/{other}/v1")),
        ] {
            let mut body = json!({"provider": "mine", "base_url": url, "model": "m", "key": KEY});
            body[field] = json!(value);
            let (status, said) = call(&engine, "POST", "/v1/connections", body).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{field} {start}");
            assert!(!said.to_string().contains(&other), "{said}");
        }
        for field in ["label", "model"] {
            let (status, _) = call(&engine, "PATCH", &path(&made), json!({field: other})).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{field} {start}");
        }
    }
    let saved = engine.store.connections(LOCAL_WORKSPACE).unwrap();
    assert_eq!((saved.len(), saved[0].label.as_str()), (1, "mine"));
    let (status, _) = call(
        &engine,
        "PATCH",
        &path(&made),
        json!({"label": "sk-learn helper"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn a_project_lists_the_connections_it_may_use_with_their_models() {
    let dir = tempfile::tempdir().unwrap();
    let yaml = provider("yaml", &Model::default().start().await);
    let engine = open(dir.path(), vec![yaml], &Keychain::default(), |_| {});
    let url = Model::default().start().await;
    let made = connect(&engine, &url, Some(KEY)).await;
    let cloud = json!({"provider": "far", "base_url": url, "model": "big:cloud"});
    let (status, cloud) = call(&engine, "POST", "/v1/connections", cloud).await;
    assert_eq!(status, StatusCode::CREATED);
    let listed = async || {
        let path = "/v1/projects/default/connections";
        let (status, list) = call(&engine, "GET", path, Value::Null).await;
        assert_eq!(status, StatusCode::OK);
        list
    };
    let set = |policy| {
        let change = lumen_store::ProjectChange {
            llm_policy: Some(policy),
            ..Default::default()
        };
        engine
            .store
            .update_project(LOCAL_WORKSPACE, "default", &change)
            .unwrap();
    };
    let here = json!({"id": made["id"], "label": "mine", "provider": "mine",
        "model": "m1", "local": true, "status": "working"});
    let far = json!({"id": cloud["id"], "label": "far", "provider": "far",
        "model": "big:cloud", "local": false, "status": "working"});
    for policy in [LlmPolicy::LocalOnly, LlmPolicy::AskEachTime] {
        set(policy);
        assert_eq!(listed().await, json!([here]), "{policy:?}");
    }
    set(LlmPolicy::NoLlm);
    assert_eq!(listed().await, json!([]));
    set(LlmPolicy::RemoteAllowed);
    let all = listed().await;
    assert_eq!(all.as_array().unwrap().len(), 2, "{all}");
    assert!(all.as_array().unwrap().contains(&here), "{all}");
    assert!(all.as_array().unwrap().contains(&far), "{all}");

    let (status, _) = call(&engine, "GET", "/v1/projects/none/connections", Value::Null).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let mut last = None;
    for (token, groups, role, expected) in [
        ("lmn_all", "*", Role::Reader, StatusCode::OK),
        ("lmn_team", "team", Role::Admin, StatusCode::NOT_FOUND),
    ] {
        let made = engine
            .store
            .insert_api_key(token, token, &hash_key(token), &[groups.into()], Some(role))
            .unwrap();
        last = Some(made.id);
        let path = "/v1/projects/default/connections";
        let (status, said) = send(&engine, "GET", path, "", Some(token)).await;
        assert_eq!(status, expected, "{token} {said}");
        assert!(!said.contains(&url), "{said}");
    }

    let new = lumen_store::NewProject {
        name: "Team".into(),
        goal: String::new(),
        instructions: String::new(),
        llm_policy: LlmPolicy::RemoteAllowed,
        default_connection_id: None,
    };
    let team = engine
        .store
        .create_project(LOCAL_WORKSPACE, &new, &format!("key:{}", last.unwrap()))
        .unwrap();
    let path = format!("/v1/projects/{}/connections", team.id);
    let (status, said) = send(&engine, "GET", &path, "", Some("lmn_team")).await;
    assert_eq!((status, said.as_str()), (StatusCode::OK, "[]"));
}

#[tokio::test]
async fn a_change_that_does_not_work_leaves_everything_as_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let keychain = Keychain::default();
    let model = Model::default();
    let engine = open(dir.path(), vec![], &keychain, |_| {});
    fill(&engine, LlmPolicy::LocalOnly).await;
    let made = connect(&engine, &model.start().await, Some(KEY)).await;
    let saved = engine.store.connections(LOCAL_WORKSPACE).unwrap();
    let kept = || {
        let kept = keychain.kept.lock().unwrap();
        kept.iter()
            .map(|(name, key)| (name.clone(), key.expose().to_string()))
            .collect::<Vec<_>>()
    };
    let before = kept();
    let long = "m".repeat(201);
    for (change, reason) in [
        (json!({"key": "wrong"}), "did not accept this key"),
        (
            json!({"key": "wrong", "model": "m2", "label": "x"}),
            "did not accept this key",
        ),
        (json!({"model": long}), "model"),
        (json!({"model": long, "key": KEY}), "model"),
        (json!({"label": long, "key": KEY}), "name"),
    ] {
        let (status, said) = call(&engine, "PATCH", &path(&made), change).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{said}");
        let detail = said["detail"].as_str().unwrap();
        assert!(detail.contains(reason), "{detail}");
        assert_eq!(engine.store.connections(LOCAL_WORKSPACE).unwrap(), saved);
        assert_eq!(kept(), before);
        assert_eq!(generator(&ask(&engine, None).await), "mine/m1");
    }
    model.out_of_order.store(true, Ordering::SeqCst);
    let change = json!({"model": "m2"});
    let (status, _) = call(&engine, "PATCH", &path(&made), change).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(engine.store.connections(LOCAL_WORKSPACE).unwrap(), saved);
    model.out_of_order.store(false, Ordering::SeqCst);
    drop(engine);

    let engine = open(dir.path(), vec![], &keychain, |_| {});
    engine.load_connections().await.unwrap();
    assert_eq!(generator(&ask(&engine, None).await), "mine/m1");
}

#[tokio::test]
async fn a_model_name_that_is_too_long_adds_no_connection_and_no_key() {
    let dir = tempfile::tempdir().unwrap();
    let keychain = Keychain::default();
    let engine = open(dir.path(), vec![], &keychain, |_| {});
    let url = Model::default().start().await;
    let body = json!({"provider": "mine", "base_url": url, "model": "m".repeat(201), "key": KEY});
    let (status, _) = call(&engine, "POST", "/v1/connections", body).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let saved = engine.store.connections(LOCAL_WORKSPACE).unwrap();
    assert!(saved.is_empty(), "{saved:?}");
    assert!(keychain.kept.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_connection_removed_or_changed_during_a_change_keeps_no_new_key() {
    for (method, meanwhile, expected, keys) in [
        ("DELETE", Value::Null, StatusCode::NOT_FOUND, 0),
        ("PATCH", json!({"model": "m3"}), StatusCode::CONFLICT, 1),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let keychain = Keychain::default();
        let model = Model::default();
        let engine = open(dir.path(), vec![], &keychain, |_| {});
        let made = connect(&engine, &model.start().await, Some(KEY)).await;
        let gate = Arc::new(Semaphore::new(0));
        *model.test_waits.lock().unwrap() = Some(gate.clone());
        let before = model.count();
        let running = tokio::spawn({
            let (engine, path) = (engine.clone(), path(&made));
            async move { call(&engine, "PATCH", &path, json!({"key": KEY, "model": "m2"})).await }
        });
        model.asked_after(before).await;
        *model.test_waits.lock().unwrap() = None;
        let (status, said) = call(&engine, method, &path(&made), meanwhile).await;
        assert_eq!(status, StatusCode::OK, "{said}");
        gate.add_permits(1);
        let (status, said) = running.await.unwrap();
        assert_eq!(status, expected, "{said}");
        assert_eq!(keychain.kept.lock().unwrap().len(), keys, "{method}");
        let saved = engine.store.connections(LOCAL_WORKSPACE).unwrap();
        let models: Vec<_> = saved.iter().filter_map(|c| c.model()).collect();
        assert_eq!(models, vec!["m3"; keys], "{method}");
    }
}

#[tokio::test]
async fn a_short_outage_shows_its_problem_and_the_connection_stays_the_default() {
    let dir = tempfile::tempdir().unwrap();
    let (configured, connected) = (Model::default(), Model::default());
    let yaml = provider("yaml", &configured.start().await);
    let engine = open(dir.path(), vec![yaml], &Keychain::default(), |_| {});
    fill(&engine, LlmPolicy::LocalOnly).await;
    let made = connect(&engine, &connected.start().await, Some(KEY)).await;
    let test = format!("{}/test", path(&made));

    connected.out_of_order.store(true, Ordering::SeqCst);
    let (status, tested) = call(&engine, "POST", &test, Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(tested["status"], "working");
    assert!(tested["problem"].is_string(), "{tested}");
    assert_eq!(tested["capabilities"]["text"], "works");

    connected.out_of_order.store(false, Ordering::SeqCst);
    assert_eq!(generator(&ask(&engine, None).await), "mine/m1");
    let (_, tested) = call(&engine, "POST", &test, Value::Null).await;
    assert_eq!(tested["problem"], Value::Null);
    assert_eq!(tested["capabilities"], made["capabilities"]);
}

#[tokio::test]
async fn an_answer_is_kept_under_the_model_that_wrote_it() {
    let dir = tempfile::tempdir().unwrap();
    let gate = Arc::new(Notify::new());
    let model = Model {
        waits: Some(gate.clone()),
        ..Model::default()
    };
    let engine = open(dir.path(), vec![], &Keychain::default(), |_| {});
    fill(&engine, LlmPolicy::LocalOnly).await;
    let made = connect(&engine, &model.start().await, Some(KEY)).await;
    let before = model.count();
    let running = tokio::spawn({
        let engine = engine.clone();
        async move { ask(&engine, None).await }
    });
    model.asked_after(before).await;
    let (status, _) = call(&engine, "PATCH", &path(&made), json!({"model": "m2"})).await;
    assert_eq!(status, StatusCode::OK);
    gate.notify_one();
    assert_eq!(generator(&running.await.unwrap()), "mine/m1");

    let before = model.count();
    gate.notify_one();
    assert_eq!(generator(&ask(&engine, None).await), "mine/m2");
    assert_eq!(model.count(), before + 1);
}

#[tokio::test]
async fn a_cloud_model_named_by_the_pipeline_is_not_asked_for_a_local_only_collection() {
    for (policy, asked) in [(LlmPolicy::LocalOnly, 0), (LlmPolicy::RemoteAllowed, 1)] {
        let dir = tempfile::tempdir().unwrap();
        let model = Model::default();
        let here = provider("here", &model.start().await);
        let engine = open(dir.path(), vec![here], &Keychain::default(), |c| {
            c.pipeline.generation.model = Some("big:cloud".into());
        });
        fill(&engine, policy).await;
        ask(&engine, None).await;
        assert_eq!(model.count(), asked, "{policy:?}");
    }
}

#[tokio::test]
async fn a_spending_limit_says_why_the_model_was_not_asked() {
    let dir = tempfile::tempdir().unwrap();
    let model = Model::default();
    let engine = open(dir.path(), Vec::new(), &Keychain::default(), |_| {});
    fill(&engine, LlmPolicy::RemoteAllowed).await;
    let body = json!({"provider": "mine", "base_url": model.start().await, "model": "m1-cloud", "key": KEY});
    let (status, made) = call(&engine, "POST", "/v1/connections", body).await;
    assert_eq!(status, StatusCode::CREATED, "{made}");
    let limit = json!({"amount_usd": 1.0, "action": "stop"});
    let limits = format!("{}/limits/day", path(&made));
    let (status, said) = call(&engine, "PUT", &limits, limit).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{said}");
    let before = model.count();
    let events = ask(&engine, made["id"].as_str()).await;
    let failed = event(&events, "model_failed").unwrap();
    let message = failed["message"].as_str().unwrap();
    assert!(
        message.starts_with("Lumen knows no price for m1-cloud"),
        "{message}"
    );
    assert_eq!(generator(&events), "extractive (spending_limit)");
    assert_eq!(model.count(), before);
}
