use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine;
use lumen_core::{Error, Result};
use lumen_server::secrets::{Keychain, MemorySecrets, Secret, SecretPlace, SecretStore, Secrets};
use lumen_store::{
    ConnectionMethod, ConnectionStatus, LOCAL_WORKSPACE, NewConnection, SecretRef, Store,
};

const MARKED: &str = "sk-marked-7f3a91c2e5d84b06";
const SQLITE_LOCKS: std::ops::Range<usize> = 120..129;

struct Refusing;

impl SecretStore for Refusing {
    fn save(&self, _: &SecretRef, _: &Secret) -> Result<()> {
        Err(Error::Storage("locked".into()))
    }

    fn read(&self, _: &SecretRef) -> Result<Option<Secret>> {
        Err(Error::Storage("locked".into()))
    }

    fn remove(&self, _: &SecretRef) -> Result<bool> {
        Err(Error::Storage("locked".into()))
    }
}

fn marked() -> Secret {
    Secret::new(MARKED).unwrap()
}

fn forms() -> Vec<Vec<u8>> {
    let utf16 = MARKED.encode_utf16().flat_map(u16::to_le_bytes).collect();
    vec![
        MARKED.as_bytes().to_vec(),
        utf16,
        base64::engine::general_purpose::STANDARD_NO_PAD
            .encode(MARKED)
            .into_bytes(),
        hex::encode(MARKED).into_bytes(),
    ]
}

fn shows_the_key(bytes: &[u8]) -> bool {
    forms()
        .iter()
        .any(|form| bytes.windows(form.len()).any(|w| w == form))
}

fn around_the_locks_of_sqlite(shm: &Path) -> Vec<u8> {
    let mut file = File::open(shm).unwrap();
    let mut bytes = vec![0; SQLITE_LOCKS.start];
    file.read_exact(&mut bytes).unwrap();
    file.seek(SeekFrom::Start(SQLITE_LOCKS.end as u64)).unwrap();
    file.read_to_end(&mut bytes).unwrap();
    bytes
}

const LOCK_VIOLATION: i32 = 33;
const PATIENCE: Duration = Duration::from_secs(10);
const PAUSE: Duration = Duration::from_millis(20);

fn search(dir: &Path) -> std::result::Result<Vec<String>, (PathBuf, io::Error)> {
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

fn hits(dir: &Path) -> Vec<String> {
    let deadline = Instant::now() + PATIENCE;
    loop {
        match search(dir) {
            Ok(found) => return found,
            Err(failed) => wait_only_for_a_lock(deadline, failed),
        }
        std::thread::sleep(PAUSE);
    }
}

#[test]
fn a_marked_key_is_in_no_file_lumen_writes() {
    let dir = tempfile::tempdir().unwrap();
    let log = Arc::new(File::create(dir.path().join("server.log")).unwrap());
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_writer(log)
        .init();
    let crash = Mutex::new(File::create(dir.path().join("crash.txt")).unwrap());
    std::panic::set_hook(Box::new(move |info| {
        writeln!(crash.lock().unwrap(), "{info}").unwrap();
    }));

    let store = Store::open(&dir.path().join("lumen.db")).unwrap();
    for (label, secrets) in [
        (
            "keychain",
            Secrets::with_keychain(Box::new(MemorySecrets::default())),
        ),
        ("refusing", Secrets::with_keychain(Box::new(Refusing))),
        ("memory", Secrets::in_memory()),
    ] {
        let secret = marked();
        let (name, place) = secrets.keep(&secret).unwrap();
        let connection = store
            .create_connection(
                LOCAL_WORKSPACE,
                &NewConnection {
                    provider: "example".into(),
                    method: ConnectionMethod::ApiKey,
                    label: label.into(),
                    base_url: Some("https://api.example.com/v1".into()),
                    model: None,
                    secret_ref: Some(name.clone()),
                },
                "owner",
            )
            .unwrap();
        store
            .record_connection_check(
                LOCAL_WORKSPACE,
                &connection.id,
                ConnectionStatus::Working,
                &serde_json::json!({"stream": true}),
            )
            .unwrap();
        let read = secrets.read(&name).unwrap();
        assert_eq!(read.as_ref().map(Secret::expose), Some(MARKED));
        tracing::info!(?secret, ?read, ?connection, ?place, "saved a key");
        let crashed = std::thread::spawn(move || panic!("cannot use {secret:?} of {connection:?}"));
        assert!(crashed.join().is_err());
    }
    let _ = std::panic::take_hook();
    store.backup_into(&dir.path().join("backup.db")).unwrap();

    for file in ["server.log", "crash.txt"] {
        let text = fs::read_to_string(dir.path().join(file)).unwrap();
        assert!(text.matches("Secret(hidden)").count() > 2, "{file}");
    }
    for file in ["lumen.db", "backup.db"] {
        assert!(dir.path().join(file).metadata().unwrap().len() > 0);
    }
    let log = fs::read(dir.path().join("lumen.db-wal")).unwrap();
    assert!(!log.is_empty() && !shows_the_key(&log));
    let index = around_the_locks_of_sqlite(&dir.path().join("lumen.db-shm"));
    assert!(!shows_the_key(&index));
    for owner in fs::read_dir(dir.path().join("owners")).unwrap() {
        assert_eq!(owner.unwrap().metadata().unwrap().len(), 0);
    }
    store.close().unwrap();
    drop(store);
    assert_eq!(hits(dir.path()), Vec::<String>::new());

    fs::write(dir.path().join("control.txt"), MARKED).unwrap();
    assert_eq!(hits(dir.path()).len(), 1);
}

#[test]
fn a_key_goes_to_the_keychain_when_there_is_one() {
    let secrets = Secrets::with_keychain(Box::new(MemorySecrets::default()));
    let (name, place) = secrets.keep(&marked()).unwrap();
    assert_eq!(place, SecretPlace::Keychain);
    assert_eq!(place.notice(), None);
    secrets.remove(&name).unwrap();
    assert!(secrets.read(&name).unwrap().is_none());
}

#[test]
fn without_a_keychain_the_key_lasts_until_lumen_closes_and_the_user_is_told() {
    for open in [Secrets::in_memory as fn() -> Secrets, || {
        Secrets::with_keychain(Box::new(Refusing))
    }] {
        let secrets = open();
        let (name, place) = secrets.keep(&marked()).unwrap();
        assert_eq!(place, SecretPlace::UntilClosed);
        assert!(place.notice().unwrap().contains("until Lumen closes"));
        assert_eq!(secrets.read(&name).unwrap().unwrap().expose(), MARKED);
        drop(secrets);
        assert!(open().read(&name).is_err());
    }
}

#[cfg(target_os = "linux")]
#[test]
fn a_computer_without_a_keychain_says_so_and_writes_no_file() {
    let dir = tempfile::tempdir().unwrap();
    let nowhere = format!("unix:path={}", dir.path().join("no-bus").display());
    let run = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "a_computer_without_a_keychain",
            "--ignored",
            "--nocapture",
        ])
        .current_dir(dir.path())
        .env("DBUS_SESSION_BUS_ADDRESS", nowhere)
        .env("HOME", dir.path())
        .env("XDG_DATA_HOME", dir.path())
        .env("XDG_RUNTIME_DIR", dir.path())
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&run.stdout);
    assert!(run.status.success(), "{text}");
    assert!(text.contains("1 passed"), "{text}");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "started by a_computer_without_a_keychain_says_so_and_writes_no_file"]
fn a_computer_without_a_keychain() {
    let error = Keychain::open().err().unwrap().to_string();
    assert!(
        error.contains("could not use the keychain of this computer"),
        "{error}"
    );
    let secrets = Secrets::open();
    let (name, place) = secrets.keep(&marked()).unwrap();
    assert_eq!(place, SecretPlace::UntilClosed);
    assert_eq!(secrets.read(&name).unwrap().unwrap().expose(), MARKED);
    let later = Secrets::open().read(&name).unwrap_err().to_string();
    assert!(later.contains("keychain"), "{later}");
    assert!(!later.contains(MARKED), "{later}");
}

#[test]
fn a_key_that_could_not_be_removed_is_reported() {
    let name = SecretRef::new();
    assert!(Secrets::in_memory().remove(&name).is_err());
    assert!(
        Secrets::with_keychain(Box::new(Refusing))
            .remove(&name)
            .is_err()
    );
}

#[test]
fn a_key_loses_the_spaces_around_it_and_cannot_be_empty() {
    assert_eq!(Secret::new(" abc\n").unwrap().expose(), "abc");
    assert!(Secret::new(" \n").is_err());
}

#[test]
#[ignore = "writes one entry to the keychain of this computer and removes it"]
fn the_keychain_of_this_computer_keeps_reads_and_removes_a_key() {
    let name = SecretRef::new();
    Keychain::open().unwrap().save(&name, &marked()).unwrap();
    let reopened = Keychain::open().unwrap();
    let read = reopened.read(&name);
    let removed = reopened.remove(&name);
    assert_eq!(read.unwrap().unwrap().expose(), MARKED);
    assert!(removed.unwrap());
    assert!(reopened.read(&name).unwrap().is_none());
    assert!(!reopened.remove(&name).unwrap());
}

#[cfg(windows)]
#[test]
fn a_locked_file_is_searched_once_its_lock_ends() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("held");
    fs::write(&path, MARKED).unwrap();
    let held = File::open(&path).unwrap();
    held.lock().unwrap();
    let release = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        drop(held);
    });
    assert_eq!(hits(dir.path()), vec![path.display().to_string()]);
    release.join().unwrap();
}
