use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine as _;
use serde_json::{Value, json};
use tracing::subscriber::DefaultGuard;

use crate::stub::{KEY, Keychain, Model, ask, fill, open, provider, send};
use lumen_core::crash;
use lumen_core::types::LlmPolicy;

fn shows_the_key(bytes: &[u8]) -> bool {
    let utf16 = KEY.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let base64 = base64::engine::general_purpose::STANDARD_NO_PAD.encode(KEY);
    [
        KEY.as_bytes().to_vec(),
        KEY.to_lowercase().into(),
        utf16,
        base64.into(),
    ]
    .iter()
    .any(|form| bytes.windows(form.len()).any(|w| w == form))
}

const LOCK_VIOLATION: i32 = 33;
const PATIENCE: Duration = Duration::from_secs(10);
const PAUSE: Duration = Duration::from_millis(20);

fn search(dir: &Path) -> Result<Vec<String>, (PathBuf, io::Error)> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(search(&path)?);
            continue;
        }
        let bytes = fs::read(&path).map_err(|error| (path.clone(), error))?;
        if shows_the_key(&bytes) {
            found.push(path.display().to_string());
        }
    }
    Ok(found)
}

fn wait_only_for_a_lock(deadline: Instant, (path, error): (PathBuf, io::Error)) {
    let locked = cfg!(windows) && error.raw_os_error() == Some(LOCK_VIOLATION);
    assert!(
        locked && Instant::now() < deadline,
        "{}: {error}",
        path.display()
    );
}

async fn hits(dir: &Path) -> Vec<String> {
    let deadline = Instant::now() + PATIENCE;
    loop {
        match search(dir) {
            Ok(found) => return found,
            Err(failed) => wait_only_for_a_lock(deadline, failed),
        }
        tokio::time::sleep(PAUSE).await;
    }
}

fn log_to(file: &Path) -> DefaultGuard {
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_writer(Arc::new(File::create(file).unwrap()))
        .finish();
    tracing::subscriber::set_default(subscriber)
}

#[tokio::test]
async fn a_marked_key_is_in_no_reply_log_database_backup_or_crash_file() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let _log = log_to(&dir.path().join("server.log"));
    let broken = Model {
        breaks: true,
        ..Model::default()
    };
    let (good, bad) = (Model::default().start().await, broken.start().await);
    let engine = open(
        &data,
        vec![provider("yaml", &good)],
        &Keychain::default(),
        |_| {},
    );
    fill(&engine, LlmPolicy::RemoteAllowed).await;
    let mut said = Vec::new();
    let mut talk = async |method: &str, path: &str, body: Value| {
        let (status, text) = send(&engine, method, path, &body.to_string(), None).await;
        said.push(format!("{method} {path}: {status} {text}"));
        (
            status.as_u16(),
            serde_json::from_str::<Value>(&text).unwrap(),
        )
    };

    let base = json!({"provider": "mine", "base_url": bad, "model": "m", "key": KEY});
    let with = |field: &str, value: Value| {
        let mut body = base.clone();
        body[field] = value;
        body
    };
    let (status, made) = talk("POST", "/v1/connections", base.clone()).await;
    assert_eq!(status, 201);
    let path = format!("/v1/connections/{}", made["id"].as_str().unwrap());
    for body in [
        with("label", json!(format!("my {KEY}"))),
        with("label", json!(KEY.to_lowercase())),
        with("provider", json!(KEY)),
        with("model", json!(KEY)),
        with(
            "base_url",
            json!(format!("https://api.example.com/{KEY}/v1")),
        ),
        with(
            "base_url",
            json!(format!("https://{KEY}@api.example.com/v1")),
        ),
        with(
            "base_url",
            json!(format!("https://api.example.com/v1?key={KEY}")),
        ),
        json!({"provider": KEY}),
    ] {
        assert_eq!(talk("POST", "/v1/connections", body).await.0, 400);
    }
    for body in [
        with("key", json!([KEY])),
        with(KEY, json!(1)),
        with("label", json!({KEY: 1})),
    ] {
        assert_eq!(talk("POST", "/v1/connections", body).await.0, 422);
    }
    for body in [json!({"label": KEY}), json!({"model": KEY})] {
        assert_eq!(talk("PATCH", &path, body).await.0, 400);
    }
    assert_eq!(talk("PATCH", &path, json!({"key": KEY})).await.0, 200);
    assert_eq!(
        talk("PATCH", &path, json!({"key": format!("{KEY}x")}))
            .await
            .0,
        400
    );
    assert_eq!(
        talk("PATCH", &path, json!({"key": format!("{KEY}\nx")}))
            .await
            .0,
        400
    );
    assert_eq!(talk("PATCH", &path, json!({"key": KEY})).await.0, 200);
    assert_eq!(
        talk("POST", &format!("{path}/test"), Value::Null).await.0,
        200
    );
    for list in [
        "/v1/connections",
        "/v1/settings",
        "/v1/audit",
        "/v1/projects/default/models",
        "/v1/projects/default/connections",
    ] {
        assert_eq!(talk("GET", list, Value::Null).await.0, 200);
    }
    let events = ask(&engine, None).await;
    assert!(events.iter().any(|e| e["type"] == "model_failed"));
    said.push(json!(events).to_string());
    said.push(send(&engine, "GET", "/metrics", "", None).await.1);
    for reply in said {
        assert!(!shows_the_key(reply.as_bytes()), "{reply}");
    }

    crash::record_panics(&data, "lumen");
    let crashed = std::thread::spawn(|| panic!("a request with {KEY} stopped")).join();
    let _ = std::panic::take_hook();
    assert!(crashed.is_err());
    assert!(
        data.join(crash::FOLDER)
            .read_dir()
            .unwrap()
            .next()
            .is_some()
    );

    engine
        .store
        .backup_into(&dir.path().join("backup.db"))
        .unwrap();
    engine.store.close().unwrap();
    drop(engine);
    let log = fs::read_to_string(dir.path().join("server.log")).unwrap();
    assert!(log.contains("provider failed"));
    assert!(data.join("lumen.db").metadata().unwrap().len() > 0);
    assert_eq!(hits(dir.path()).await, Vec::<String>::new());
    fs::write(dir.path().join("control.txt"), KEY).unwrap();
    assert_eq!(hits(dir.path()).await.len(), 1);
}

#[cfg(windows)]
#[tokio::test]
async fn a_locked_file_is_searched_once_its_lock_ends() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("held");
    fs::write(&path, KEY).unwrap();
    let held = File::open(&path).unwrap();
    held.lock().unwrap();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(200)).await;
        drop(held);
    });
    assert_eq!(hits(dir.path()).await, vec![path.display().to_string()]);
}
