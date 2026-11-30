use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::Value;

async fn dead_proxy() -> (String, Arc<AtomicUsize>) {
    let seen = Arc::new(AtomicUsize::new(0));
    let counter = seen.clone();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((socket, _)) = listener.accept().await {
            counter.fetch_add(1, Ordering::SeqCst);
            drop(socket);
        }
    });
    (format!("http://{addr}"), seen)
}

fn workspace(root: &Path) {
    let pipelines = root.join("configs").join("pipelines");
    std::fs::create_dir_all(&pipelines).unwrap();
    std::fs::write(
        pipelines.join("default.yaml"),
        "name: default\nembedder: hash-256\nrerank:\n  model: lexical\nverify:\n  model: lexical\n",
    )
    .unwrap();
    std::fs::create_dir_all(root.join("models")).unwrap();
}

async fn lumen(root: &Path, proxy: &str, args: &[&str], stdin: Option<&str>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_lumen"));
    command
        .args(args)
        .current_dir(root)
        .env("LUMEN_DATA_DIR", root.join("data"))
        .env("LUMEN_CONFIGS_DIR", root.join("configs"))
        .env("LUMEN_MODELS_DIR", root.join("models"))
        .env("LUMEN_PROFILE", "lite")
        .env_remove("LUMEN_PIPELINE")
        .env_remove("NO_PROXY")
        .env_remove("no_proxy");
    for name in [
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "ALL_PROXY",
        "http_proxy",
        "https_proxy",
        "all_proxy",
    ] {
        command.env(name, proxy);
    }
    let input = stdin.map(String::from);
    tokio::task::spawn_blocking(move || {
        use std::io::Write;
        command
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        let mut child = command.spawn().unwrap();
        let mut pipe = child.stdin.take().unwrap();
        if let Some(input) = input {
            pipe.write_all(input.as_bytes()).unwrap();
        }
        drop(pipe);
        child.wait_with_output().unwrap()
    })
    .await
    .unwrap()
}

fn failed(output: &Output) -> String {
    assert!(!output.status.success(), "expected a failure");
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn actionable(message: &str, cause: &str, setting: &str, anchor: &str) {
    assert!(
        message.contains(cause),
        "cause '{cause}' missing: {message}"
    );
    assert!(
        message.contains(setting),
        "setting '{setting}' missing: {message}"
    );
    let fix = format!("{}#{anchor}", lumen_core::TROUBLESHOOTING);
    assert!(message.contains(&fix), "fix '{fix}' missing: {message}");
}

fn problem_detail(stderr: &str) -> String {
    let problem: Value = serde_json::from_str(stderr.lines().last().unwrap()).unwrap();
    problem["detail"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn no_network_on_pull_names_the_proxy_setting_and_a_manual_copy() {
    let dir = tempfile::tempdir().unwrap();
    workspace(dir.path());
    let (proxy, _) = dead_proxy().await;
    let output = lumen(dir.path(), &proxy, &["pull", "nli-deberta-v3-xsmall"], None).await;
    let stderr = failed(&output);
    actionable(&stderr, "cannot download", "HTTPS_PROXY", "no-network");
    assert!(stderr.contains("by hand"), "{stderr}");
}

#[tokio::test]
async fn unknown_model_lists_the_known_ids() {
    let dir = tempfile::tempdir().unwrap();
    workspace(dir.path());
    let (proxy, seen) = dead_proxy().await;
    let output = lumen(dir.path(), &proxy, &["pull", "no-such-model"], None).await;
    let stderr = failed(&output);
    actionable(
        &stderr,
        "no-such-model",
        "nli-deberta-v3-xsmall",
        "unknown-model",
    );
    assert_eq!(seen.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn missing_model_names_the_models_folder_and_the_pull_command() {
    let dir = tempfile::tempdir().unwrap();
    workspace(dir.path());
    std::fs::write(
        dir.path().join("configs/pipelines/default.yaml"),
        "name: default\nembedder: hash-256\nrerank:\n  model: lexical\nverify:\n  model: nli-deberta-v3-xsmall\n",
    )
    .unwrap();
    let (proxy, seen) = dead_proxy().await;
    let input =
        "{\"format\": \"lumen-verify/0.1\", \"answer\": \"A b c.\", \"passages\": [\"A b c.\"]}\n";
    let output = lumen(dir.path(), &proxy, &["verify", "-"], Some(input)).await;
    let stderr = failed(&output);
    assert_eq!(output.status.code(), Some(3), "{stderr}");
    assert!(stderr.contains("not downloaded"), "{stderr}");
    assert!(stderr.contains("LUMEN_MODELS_DIR"), "{stderr}");
    assert!(
        stderr.contains("lumen pull nli-deberta-v3-xsmall"),
        "{stderr}"
    );
    assert_eq!(seen.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn bad_input_line_names_the_line_the_source_and_the_format() {
    let dir = tempfile::tempdir().unwrap();
    workspace(dir.path());
    let (proxy, seen) = dead_proxy().await;
    let input = "{\"answer\": \"A b c.\", \"passages\": [\"A b c.\"]}\nnot json\n";
    let output = lumen(dir.path(), &proxy, &["verify", "-"], Some(input)).await;
    assert_eq!(output.status.code(), Some(2));
    let detail = problem_detail(&failed(&output));
    actionable(&detail, "line 2:", "input stdin", "bad-input");
    assert_eq!(seen.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn bad_input_file_that_does_not_exist_is_named() {
    let dir = tempfile::tempdir().unwrap();
    workspace(dir.path());
    let (proxy, _) = dead_proxy().await;
    let output = lumen(dir.path(), &proxy, &["verify", "missing.jsonl"], None).await;
    assert_eq!(output.status.code(), Some(2));
    let detail = problem_detail(&failed(&output));
    actionable(
        &detail,
        "cannot read missing.jsonl",
        "pass - to read stdin",
        "bad-input",
    );
}

#[tokio::test]
async fn bad_input_unknown_collection_names_the_ingest_command() {
    let dir = tempfile::tempdir().unwrap();
    workspace(dir.path());
    let (proxy, _) = dead_proxy().await;
    let args = ["query", "how", "--collection", "nope"];
    let stderr = failed(&lumen(dir.path(), &proxy, &args, None).await);
    actionable(
        &stderr,
        "collection 'nope'",
        "lumen ingest <path> --collection nope",
        "bad-input",
    );
}

#[tokio::test]
async fn bad_input_missing_path_leaves_no_empty_collection() {
    let dir = tempfile::tempdir().unwrap();
    workspace(dir.path());
    let (proxy, _) = dead_proxy().await;
    let args = ["ingest", "nowhere", "--collection", "ghost"];
    let stderr = failed(&lumen(dir.path(), &proxy, &args, None).await);
    actionable(&stderr, "path nowhere", "check the path", "bad-input");
    let listed = lumen(dir.path(), &proxy, &["collection", "list"], None).await;
    assert!(listed.status.success());
    assert!(!String::from_utf8_lossy(&listed.stdout).contains("ghost"));
    assert!(String::from_utf8_lossy(&listed.stderr).contains("lumen ingest <path> --collection"));
    let indexes = lumen(dir.path(), &proxy, &["index", "list"], None).await;
    assert!(indexes.status.success());
    assert!(indexes.stdout.is_empty());
    assert!(String::from_utf8_lossy(&indexes.stderr).contains("no indexes yet"));
}

fn sources(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs") {
            found.push(path);
        }
    }
}

fn anchors(text: &str) -> impl Iterator<Item = String> + '_ {
    text.match_indices("}#").map(move |(at, _)| {
        text[at + 2..]
            .chars()
            .take_while(|c| c.is_ascii_lowercase() || *c == '-')
            .collect()
    })
}

#[test]
fn every_linked_troubleshooting_anchor_is_a_heading() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let page = std::fs::read_to_string(root.join("docs/book/src/troubleshooting.md")).unwrap();
    let headings: BTreeSet<String> = page
        .lines()
        .filter_map(|l| l.strip_prefix("## "))
        .map(|h| h.trim().to_lowercase().replace(' ', "-"))
        .collect();
    let mut files = Vec::new();
    sources(&root.join("crates"), &mut files);
    let mut linked = BTreeSet::new();
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        if text.contains("TROUBLESHOOTING") {
            linked.extend(anchors(&text).filter(|a| !a.is_empty()));
        }
    }
    assert!(linked.len() >= 8, "{linked:?}");
    let missing: Vec<_> = linked.difference(&headings).collect();
    assert!(missing.is_empty(), "anchors without a heading: {missing:?}");
}
