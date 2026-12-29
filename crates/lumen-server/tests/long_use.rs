use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::http::Request;
use lumen_core::config::PipelineConfig;
use lumen_core::types::LlmPolicy;
use lumen_server::{Engine, ServerConfig};
use lumen_store::{
    DEFAULT_PROJECT, LOCAL_WORKSPACE, MessageRole, MessageStatus, NewMessage, NewSource, Part,
};
use serde_json::{Value, json};
use tower::ServiceExt;

const DAYS: usize = 14;
const FILES: usize = 40;
const REPLACED_PER_DAY: usize = 4;
const EDITED_PER_DAY: usize = 4;
const RESTART_EVERY: usize = 3;
const DAY_MS: i64 = 86_400_000;
const SETTLED_AFTER_DAY: usize = 4;
const MEMORY_GROWTH_KB: u64 = 128 * 1024;

fn engine(data: &Path) -> Arc<Engine> {
    let mut pipeline = PipelineConfig {
        embedder: "hash-256".into(),
        ..PipelineConfig::default()
    };
    pipeline.verify.model = "lexical".into();
    pipeline.rerank.model = "lexical".into();
    Engine::new(ServerConfig {
        data_dir: data.to_path_buf(),
        configs_dir: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../configs"),
        models_dir: data.join("models"),
        web_dir: None,
        pipeline,
        providers: Vec::new(),
        vector_backend: "flat".into(),
        qdrant_url: None,
        require_auth: false,
        rate_per_minute: 60_000,
        latency_budget_ms: 20_000,
        no_llm: true,
        verify_open: true,
        verify_limits: lumen_verify::Limits::default(),
        glossary: Default::default(),
        sampling: Default::default(),
        capture_verify: true,
        retention_days: 7,
        review: Default::default(),
        consolidation: Default::default(),
    })
    .unwrap()
}

async fn send(engine: &Arc<Engine>, method: &str, uri: &str, body: Value) -> Value {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json");
    let body = match body {
        Value::Null => Body::empty(),
        body => Body::from(body.to_string()),
    };
    let response = lumen_server::api::router(engine.clone())
        .oneshot(request.body(body).unwrap())
        .await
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

async fn synced(engine: &Arc<Engine>, source: &str) {
    send(
        engine,
        "POST",
        &format!("/v1/sources/{source}/sync"),
        Value::Null,
    )
    .await;
    for _ in 0..12_000 {
        let found = send(engine, "GET", &format!("/v1/sources/{source}"), Value::Null).await;
        if found["state"] != "reading" {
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

async fn found(engine: &Arc<Engine>, number: usize) -> Vec<(String, String)> {
    let body = json!({ "collection": "docs", "query": word(number) });
    let reply = send(engine, "POST", "/v1/retrieve", body).await;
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
    for table in ["jobs", "indexes"] {
        database
            .execute(
                &format!("UPDATE {table} SET heartbeat_at = heartbeat_at - ?1"),
                [DAY_MS],
            )
            .unwrap();
    }
    for table in ["traces", "conversations", "messages"] {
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
    let mut running = engine(&data);
    let collection = running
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
        .store
        .create_source(LOCAL_WORKSPACE, &new, "owner")
        .unwrap()
        .id;
    synced(&running, &source).await;

    let mut next = FILES;
    let mut settled = None;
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
        talk(&running, day);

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

        sleep_a_day(&data);
        if day % RESTART_EVERY == 0 {
            drop(running);
            running = engine(&data);
        }
        if day == SETTLED_AFTER_DAY {
            settled = resident_kb();
        }
    }

    let documents = running.store.documents(&collection.id).unwrap();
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
    let conversations = running
        .store
        .conversations(LOCAL_WORKSPACE, &Default::default())
        .unwrap();
    assert_eq!(conversations.len(), DAYS);
    for conversation in conversations {
        let messages = running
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
    healthy(&data);
}
