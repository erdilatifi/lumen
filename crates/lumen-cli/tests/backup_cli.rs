use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

const DOC: &str = "# Borrowing\n\nAt any given time, you can have either one mutable reference or any number of immutable references. References must always be valid.\n";
const QUESTION: &str = "How many mutable references can exist at a time?";

fn workspace(root: &Path) {
    let pipelines = root.join("configs").join("pipelines");
    std::fs::create_dir_all(&pipelines).unwrap();
    std::fs::write(
        pipelines.join("default.yaml"),
        "name: default\nembedder: hash-256\nrerank:\n  model: lexical\nverify:\n  model: lexical\n",
    )
    .unwrap();
    let docs = root.join("docs");
    std::fs::create_dir_all(&docs).unwrap();
    std::fs::write(docs.join("borrowing.md"), DOC).unwrap();
}

fn command(root: &Path, data: &str, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_lumen"));
    command
        .args(args)
        .current_dir(root)
        .env("LUMEN_DATA_DIR", root.join(data))
        .env("LUMEN_CONFIGS_DIR", root.join("configs"))
        .env("LUMEN_MODELS_DIR", root.join("models"))
        .env("LUMEN_PROFILE", "lite")
        .env("LUMEN_NO_LLM", "true")
        .env_remove("LUMEN_LLM_PROVIDER")
        .env_remove("LUMEN_PIPELINE")
        .env_remove("LUMEN_BACKUP_DIR");
    command
}

fn lumen(root: &Path, data: &str, args: &[&str]) -> Output {
    command(root, data, args).output().unwrap()
}

fn ok(output: &Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn answer(root: &Path, data: &str) -> (String, bool) {
    let stdout = ok(&lumen(
        root,
        data,
        &["ask", QUESTION, "--collection", "docs", "--json"],
    ));
    let events: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    let done = events
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["type"] == "done")
        .unwrap()
        .clone();
    (
        done["answer"].as_str().unwrap().to_string(),
        done["abstained"].as_bool().unwrap(),
    )
}

#[test]
fn a_restored_backup_answers_like_the_original() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    workspace(root);
    let docs = root.join("docs");
    ok(&lumen(
        root,
        "data",
        &["ingest", docs.to_str().unwrap(), "--collection", "docs"],
    ));
    let before = answer(root, "data");
    assert!(before.0.contains("mutable reference"), "{before:?}");

    let upgrade_copies = root.join("data").join("backups");
    std::fs::create_dir_all(&upgrade_copies).unwrap();
    std::fs::write(upgrade_copies.join("before-0.1.0.db"), "").unwrap();

    let backup = root.join("backup");
    ok(&lumen(root, "data", &["backup", backup.to_str().unwrap()]));
    assert!(backup.join("lumen.db").is_file());
    assert!(backup.join("indexes").is_dir());
    assert!(!backup.join("backups").exists());
    let again = lumen(root, "data", &["backup", backup.to_str().unwrap()]);
    assert!(!again.status.success());
    assert!(String::from_utf8_lossy(&again.stderr).contains("is not empty"));

    ok(&lumen(
        root,
        "restored",
        &["restore", backup.to_str().unwrap()],
    ));
    assert_eq!(answer(root, "restored"), before);

    let over = lumen(root, "data", &["restore", backup.to_str().unwrap()]);
    assert!(!over.status.success());
    assert!(String::from_utf8_lossy(&over.stderr).contains("already holds a database"));
}

fn finished_backup(folder: &Path) -> Option<std::path::PathBuf> {
    std::fs::read_dir(folder)
        .ok()?
        .filter_map(|entry| Some(entry.ok()?.path()))
        .find(|path| path.extension().is_none())
}

#[test]
fn a_daily_backup_of_a_running_server_restores_elsewhere_without_keys() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    workspace(root);
    let docs = root.join("docs");
    ok(&lumen(
        root,
        "data",
        &["ingest", docs.to_str().unwrap(), "--collection", "docs"],
    ));
    let before = answer(root, "data");
    for key in ["share.key", "proxy.token"] {
        std::fs::write(root.join("data").join(key), "secret").unwrap();
    }

    let saved = root.join("saved");
    let mut server = command(root, "data", &["serve", "--port", "0", "--supervised"])
        .env("LUMEN_BACKUP_DIR", &saved)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let started = Instant::now();
    while finished_backup(&saved).is_none() && started.elapsed() < Duration::from_secs(60) {
        std::thread::sleep(Duration::from_millis(100));
    }
    drop(server.stdin.take());
    server.wait().unwrap();
    let backup = finished_backup(&saved).expect("no daily backup was written");

    assert!(!backup.join("share.key").exists());
    assert!(!backup.join("proxy.token").exists());
    ok(&lumen(
        root,
        "second",
        &["restore", backup.to_str().unwrap()],
    ));
    assert!(backup.join("lumen-daily-backup").is_file());
    assert!(!root.join("second").join("lumen-daily-backup").exists());
    assert_eq!(answer(root, "second"), before);
}

struct Server {
    child: std::process::Child,
    address: String,
}

impl Server {
    fn start(root: &Path, data: &str) -> Self {
        let mut child = command(root, data, &["serve", "--port", "0", "--supervised"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut address = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        Self {
            child,
            address: address.trim().to_string(),
        }
    }

    fn post(&self, path: &str, body: &str) -> String {
        let mut stream = TcpStream::connect(&self.address).unwrap();
        write!(
            stream,
            "POST {path} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            self.address,
            body.len()
        )
        .unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        response
    }

    fn stop(mut self) {
        drop(self.child.stdin.take());
        self.child.wait().unwrap();
    }
}

fn folder(path: &Path) -> String {
    serde_json::json!({ "folder": path }).to_string()
}

#[test]
fn an_export_restores_into_an_empty_server_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    workspace(root);
    let docs = root.join("docs");
    ok(&lumen(
        root,
        "data",
        &["ingest", docs.to_str().unwrap(), "--collection", "docs"],
    ));
    let before = answer(root, "data");
    std::fs::write(root.join("data").join("share.key"), "secret").unwrap();

    let saved = root.join("saved");
    let first = Server::start(root, "data");
    let exported = first.post("/v1/backup/export", &folder(&saved));
    first.stop();
    assert!(exported.starts_with("HTTP/1.1 200"), "{exported}");
    let export = finished_backup(&saved).expect("no export was written");
    assert!(!export.join("share.key").exists());

    let second = Server::start(root, "second");
    let accepted = second.post("/v1/backup/restore", &folder(&export));
    second.stop();
    assert!(accepted.starts_with("HTTP/1.1 202"), "{accepted}");

    Server::start(root, "second").stop();
    assert_eq!(answer(root, "second"), before);
}
