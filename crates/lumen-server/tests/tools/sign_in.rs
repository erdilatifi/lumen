use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::http::StatusCode;
use lumen_server::Engine;
use lumen_server::secrets::{MemorySecrets, Secret, SecretStore};
use lumen_store::{LOCAL_WORKSPACE, SecretRef};
use reqwest::Url;
use serde_json::{Value, json};

use crate::stub::{ToolMaker, call, open, open_with, send};
use crate::{add, kept, look, path, secret_of};

struct Case {
    _dir: tempfile::TempDir,
    engine: Arc<Engine>,
    maker: ToolMaker,
    server: Value,
}

impl Case {
    async fn new(role: &'static str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let engine = open(dir.path(), false);
        Self::with(dir, engine, role).await
    }

    async fn with(dir: tempfile::TempDir, engine: Arc<Engine>, role: &'static str) -> Self {
        let (maker, url) = ToolMaker::start(role).await;
        let body = json!({"name": "notes", "route": "local_web", "url": url});
        let server = add(&engine, body).await;
        Self {
            _dir: dir,
            engine,
            maker,
            server,
        }
    }

    fn route(&self) -> String {
        format!("{}/sign-in", path(&self.server))
    }

    async fn begin(&self) -> Value {
        let (status, start) = call(&self.engine, "POST", &self.route(), json!({})).await;
        assert_eq!(status, StatusCode::OK, "{start}");
        start
    }

    async fn state(&self) -> Value {
        let (status, state) = call(&self.engine, "GET", &self.route(), Value::Null).await;
        assert_eq!(status, StatusCode::OK, "{state}");
        state
    }

    async fn settled(&self) -> Value {
        for _ in 0..200 {
            let state = self.state().await;
            if state["state"] != "waiting" {
                return state;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the sign-in did not end");
    }

    async fn sign_in(&self) {
        let start = self.begin().await;
        assert_eq!(answer(&start, "code=c1", None).await, StatusCode::OK);
        assert_eq!(self.settled().await["state"], "done");
    }

    async fn sign_in_needed(&self) -> bool {
        look(&self.engine, &self.server).await["sign_in_needed"] == true
    }

    fn renewals(&self) -> usize {
        let asked = self.maker.asked.lock().unwrap();
        let renews = |form: &&_| {
            let form: &std::collections::HashMap<String, String> = form;
            form["grant_type"] == "refresh_token"
        };
        asked.iter().filter(renews).count()
    }
}

async fn answer(start: &Value, query: &str, state: Option<&str>) -> StatusCode {
    let page = Url::parse(start["page"].as_str().unwrap()).unwrap();
    let part = |name: &str| {
        let found = page.query_pairs().find(|(k, _)| k == name);
        found.unwrap().1.into_owned()
    };
    let state = state.map_or_else(|| part("state"), String::from);
    let url = format!("{}?{query}&state={state}", part("redirect_uri"));
    let sent = reqwest::get(url).await.unwrap();
    StatusCode::from_u16(sent.status().as_u16()).unwrap()
}

async fn answer_late(start: &Value) {
    let page = Url::parse(start["page"].as_str().unwrap()).unwrap();
    let part = |name: &str| {
        let found = page.query_pairs().find(|(k, _)| k == name);
        found.unwrap().1.into_owned()
    };
    let url = format!("{}?code=c2&state={}", part("redirect_uri"), part("state"));
    let _ = reqwest::get(url).await;
}

async fn replace_key(case: &Case, body: Value) {
    let key = format!("{}/key", path(&case.server));
    let (status, changed) = call(&case.engine, "PUT", &key, body).await;
    assert_eq!(status, StatusCode::OK, "{changed}");
}

#[derive(Default, Clone)]
struct Tracked {
    kept: Arc<MemorySecrets>,
    names: Arc<Mutex<HashSet<SecretRef>>>,
}

impl SecretStore for Tracked {
    fn save(&self, name: &SecretRef, secret: &Secret) -> lumen_core::Result<()> {
        self.names.lock().unwrap().insert(name.clone());
        self.kept.save(name, secret)
    }

    fn read(&self, name: &SecretRef) -> lumen_core::Result<Option<Secret>> {
        self.kept.read(name)
    }

    fn remove(&self, name: &SecretRef) -> lumen_core::Result<bool> {
        self.names.lock().unwrap().remove(name);
        self.kept.remove(name)
    }
}

#[tokio::test]
async fn a_removed_key_is_not_brought_back_by_an_open_sign_in() {
    let case = Case::new("sign-in").await;
    case.sign_in().await;
    let start = case.begin().await;
    replace_key(&case, json!({})).await;
    answer_late(&start).await;
    assert_eq!(case.settled().await["state"], "not_started");
    assert!(secret_of(&case.engine, &case.server).is_none());
}

#[tokio::test]
async fn a_typed_key_is_not_replaced_by_an_open_sign_in() {
    let case = Case::new("sign-in").await;
    let start = case.begin().await;
    replace_key(&case, json!({"key": "Marked-Typed-Key"})).await;
    let typed = secret_of(&case.engine, &case.server).unwrap();
    answer_late(&start).await;
    assert_eq!(case.settled().await["state"], "not_started");
    assert_eq!(secret_of(&case.engine, &case.server), Some(typed));
}

#[tokio::test]
async fn a_code_that_is_being_exchanged_keeps_nothing_after_the_key_is_removed() {
    let case = Case::new("sign-in").await;
    let start = case.begin().await;
    let exchange = case.maker.hold("/token");
    assert_eq!(answer(&start, "code=c1", None).await, StatusCode::OK);
    exchange.arrived.notified().await;
    replace_key(&case, json!({})).await;
    exchange.release.notify_one();
    for _ in 0..20 {
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(secret_of(&case.engine, &case.server).is_none());
    }
}

#[tokio::test]
async fn a_sign_in_that_is_being_prepared_ends_with_the_key() {
    let case = Case::new("sign-in").await;
    let registering = case.maker.hold("/register");
    let (engine, route) = (case.engine.clone(), case.route());
    let beginning = tokio::spawn(async move { call(&engine, "POST", &route, json!({})).await });
    registering.arrived.notified().await;
    replace_key(&case, json!({})).await;
    registering.release.notify_one();
    let (status, answered) = beginning.await.unwrap();
    assert_eq!(status, StatusCode::BAD_REQUEST, "{answered}");
    assert_eq!(case.state().await["state"], "not_started");
}

#[tokio::test]
async fn a_server_is_not_removed_while_its_key_is_renewed() {
    let dir = tempfile::tempdir().unwrap();
    let keychain = Tracked::default();
    let names = keychain.names.clone();
    let engine = open_with(dir.path(), false, Box::new(keychain));
    let case = Case::with(dir, engine, "sign-in").await;
    case.sign_in().await;
    case.maker.ends_the_key();
    let renewal = case.maker.hold("/token");
    let looked = format!("{}/look", path(&case.server));
    let engine = case.engine.clone();
    let looking = tokio::spawn(async move { call(&engine, "POST", &looked, Value::Null).await });
    renewal.arrived.notified().await;
    let (engine, server) = (case.engine.clone(), path(&case.server));
    let removing = tokio::spawn(async move { call(&engine, "DELETE", &server, Value::Null).await });
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(
        !removing.is_finished(),
        "removed in the middle of a renewal"
    );
    renewal.release.notify_one();
    assert_eq!(removing.await.unwrap().0, StatusCode::NO_CONTENT);
    looking.await.unwrap();
    assert!(names.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_sign_in_shows_where_and_what_for_and_then_gives_the_tools() {
    let case = Case::new("sign-in").await;
    assert!(case.sign_in_needed().await);
    assert_eq!(case.state().await["state"], "not_started");
    let start = case.begin().await;
    let own = Url::parse(case.server["url"].as_str().unwrap()).unwrap();
    let host = format!("127.0.0.1:{}", own.port().unwrap());
    assert_eq!(start["host"], host);
    assert_eq!(start["rights"], json!(["notes:read"]));
    assert_eq!(case.state().await["state"], "waiting");
    assert!(case.maker.asked.lock().unwrap().is_empty());

    assert_eq!(answer(&start, "code=c1", None).await, StatusCode::OK);
    assert_eq!(case.settled().await["state"], "done");
    let seen = look(&case.engine, &case.server).await;
    assert_eq!(seen["tools"][0]["name"], "read");

    let entry = kept(
        &case.engine,
        &secret_of(&case.engine, &case.server).unwrap(),
    )
    .unwrap();
    assert!(entry.contains("long-key-1") && !entry.contains("short-key-1"));
    let (_, list) = send(&case.engine, "GET", "/v1/tool-servers", "", None).await;
    assert!(list.contains("\"has_key\":true") && !list.contains("-key-1"));
}

#[tokio::test]
async fn an_answer_that_lumen_did_not_ask_for_changes_nothing() {
    let case = Case::new("sign-in").await;
    let start = case.begin().await;
    let foreign = answer(&start, "code=c1", Some("foreign")).await;
    assert_eq!(foreign, StatusCode::BAD_REQUEST);
    assert_eq!(case.state().await["state"], "waiting");
    assert!(case.maker.asked.lock().unwrap().is_empty());
    assert_eq!(answer(&start, "code=c1", None).await, StatusCode::OK);
    assert_eq!(case.settled().await["state"], "done");
}

#[tokio::test]
async fn a_refused_sign_in_is_told_and_keeps_no_key() {
    let case = Case::new("sign-in").await;
    let start = case.begin().await;
    answer(&start, "error=access_denied", None).await;
    let state = case.settled().await;
    assert_eq!(state["state"], "failed");
    assert!(state["notice"].is_string());
    assert!(secret_of(&case.engine, &case.server).is_none());
}

#[tokio::test]
async fn a_new_sign_in_takes_the_place_of_an_open_one() {
    let case = Case::new("sign-in").await;
    let first = case.begin().await;
    let second = case.begin().await;
    assert_eq!(answer(&second, "code=c1", None).await, StatusCode::OK);
    assert_eq!(case.settled().await["state"], "done");
    let page = Url::parse(first["page"].as_str().unwrap()).unwrap();
    let redirect = page.query_pairs().find(|(k, _)| k == "redirect_uri");
    assert!(reqwest::get(redirect.unwrap().1.as_ref()).await.is_err());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_key_that_ended_is_renewed_once_for_all_who_need_it() {
    let case = Case::new("sign-in").await;
    case.sign_in().await;
    case.maker.ends_the_key();
    let looks = futures::future::join_all((0..4).map(|_| case.sign_in_needed())).await;
    assert!(looks.iter().all(|needed| !needed));
    assert_eq!(case.renewals(), 1);
}

#[tokio::test]
async fn a_kept_sign_in_is_renewed_after_a_restart() {
    let case = Case::new("sign-in").await;
    case.sign_in().await;
    let before = secret_of(&case.engine, &case.server).unwrap();
    let entry = Secret::new(kept(&case.engine, &before).unwrap()).unwrap();
    let (name, _) = case.engine.secrets.get().unwrap().keep(&entry).unwrap();
    let id = case.server["id"].as_str().unwrap();
    let store = &case.engine.store;
    store
        .replace_tool_server_secret(LOCAL_WORKSPACE, id, Some(&name))
        .unwrap();
    assert!(!case.sign_in_needed().await);
    assert_eq!(case.renewals(), 1);
    let after = secret_of(&case.engine, &case.server).unwrap();
    assert!(kept(&case.engine, &after).unwrap().contains("long-key-2"));
    assert_eq!(kept(&case.engine, &name), None);
    assert!(!case.sign_in_needed().await);
    assert_eq!(case.renewals(), 1);
}

#[tokio::test]
async fn a_sign_in_that_is_over_or_forgotten_asks_again() {
    for role in ["sign-in is over", "sign-in forgets Lumen"] {
        let case = Case::new(role).await;
        case.sign_in().await;
        case.maker.ends_the_key();
        assert!(case.sign_in_needed().await, "{role}");
        case.sign_in().await;
        assert!(!case.sign_in_needed().await, "{role}");
    }
}

#[tokio::test]
async fn a_sign_in_server_without_registration_takes_the_users_own_client() {
    let case = Case::new("sign-in without register").await;
    let start = case.begin().await;
    assert_eq!(start["page"], Value::Null);
    assert_eq!(case.state().await["state"], "not_started");
    let own = json!({"client_id": "mine", "client_secret": "Marked-Client-Secret"});
    let (status, start) = call(&case.engine, "POST", &case.route(), own).await;
    assert_eq!(status, StatusCode::OK, "{start}");
    assert!(!start.to_string().contains("Marked-Client-Secret"));
    assert_eq!(answer(&start, "code=c1", None).await, StatusCode::OK);
    assert_eq!(case.settled().await["state"], "done");
    let asked = case.maker.asked.lock().unwrap()[0].clone();
    assert_eq!(asked["client_id"], "mine");
    assert_eq!(asked["client_secret"], "Marked-Client-Secret");
}

#[tokio::test]
async fn a_server_that_needs_no_sign_in_does_not_get_one() {
    let case = Case::new("honest").await;
    let (status, _) = call(&case.engine, "POST", &case.route(), json!({})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn text_that_looks_like_a_kept_sign_in_is_no_key() {
    let case = Case::new("sign-in").await;
    case.sign_in().await;
    let entry = kept(
        &case.engine,
        &secret_of(&case.engine, &case.server).unwrap(),
    );
    let key = format!("{}/key", path(&case.server));
    let (status, _) = call(&case.engine, "PUT", &key, json!({"key": entry})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_long_sign_in_survives_a_restart_and_leaves_nothing_behind() {
    let dir = tempfile::tempdir().unwrap();
    let keychain = Tracked::default();
    let names = keychain.names.clone();
    let engine = open_with(dir.path(), false, Box::new(keychain.clone()));
    let case = Case::with(dir, engine, "sign-in with long keys").await;
    case.sign_in().await;
    let kept_entries = || names.lock().unwrap().len();
    assert!(kept_entries() > 2);

    let engine = open_with(case._dir.path(), false, Box::new(keychain.clone()));
    assert_eq!(look(&engine, &case.server).await["sign_in_needed"], false);
    assert_eq!(case.renewals(), 1);
    case.maker.ends_the_key();
    assert_eq!(look(&engine, &case.server).await["sign_in_needed"], false);
    assert_eq!(case.renewals(), 2);
    assert_eq!(kept_entries(), 3);

    let head = secret_of(&engine, &case.server).unwrap();
    let part = names.lock().unwrap().iter().find(|n| **n != head).cloned();
    keychain.remove(&part.unwrap()).unwrap();
    let engine = open_with(case._dir.path(), false, Box::new(keychain.clone()));
    assert_eq!(look(&engine, &case.server).await["sign_in_needed"], true);

    let (status, removed) = call(&engine, "DELETE", &path(&case.server), Value::Null).await;
    assert!(status.is_success(), "{removed}");
    assert_eq!(kept_entries(), 0);
}
