use std::path::Path;
use std::process::{Command, Output};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use axum::http::StatusCode;

const DOC: &str = "# Borrowing\n\nAt any given time, you can have either one mutable reference or any number of immutable references. References must always be valid.\n";
const QUESTION: &str = "How many mutable references can exist at a time?";

async fn recording_llm() -> (String, Arc<AtomicUsize>) {
    let seen = Arc::new(AtomicUsize::new(0));
    let counter = seen.clone();
    let app = axum::Router::new().fallback(move || {
        let counter = counter.clone();
        async move {
            counter.fetch_add(1, Ordering::SeqCst);
            StatusCode::SERVICE_UNAVAILABLE
        }
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://{addr}/v1"), seen)
}

fn workspace(root: &Path, llm_url: &str) {
    let pipelines = root.join("configs").join("pipelines");
    std::fs::create_dir_all(&pipelines).unwrap();
    std::fs::write(
        pipelines.join("default.yaml"),
        "name: default\nembedder: hash-256\nrerank:\n  model: lexical\nverify:\n  model: lexical\n",
    )
    .unwrap();
    std::fs::write(
        root.join("configs").join("providers.yaml"),
        format!("providers:\n  - name: recorder\n    base_url: {llm_url}\n    model: m\n    local: true\n"),
    )
    .unwrap();
    let docs = root.join("docs");
    std::fs::create_dir_all(&docs).unwrap();
    std::fs::write(docs.join("borrowing.md"), DOC).unwrap();
}

async fn lumen(root: &Path, args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_lumen"));
    command
        .args(args)
        .current_dir(root)
        .env("LUMEN_DATA_DIR", root.join("data"))
        .env("LUMEN_CONFIGS_DIR", root.join("configs"))
        .env("LUMEN_MODELS_DIR", root.join("models"))
        .env("LUMEN_PROFILE", "lite")
        .env_remove("LUMEN_NO_LLM")
        .env_remove("LUMEN_LLM_PROVIDER")
        .env_remove("LUMEN_PIPELINE");
    tokio::task::spawn_blocking(move || command.output().unwrap())
        .await
        .unwrap()
}

fn ok(output: &Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn generator(stdout: &str) -> String {
    let events: serde_json::Value = serde_json::from_str(stdout).unwrap();
    events
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["type"] == "done")
        .and_then(|e| e["generator"].as_str())
        .unwrap()
        .to_string()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_cli_sends_nothing_to_an_llm_in_no_llm_mode() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (url, seen) = recording_llm().await;
    workspace(root, &url);
    let docs = root.join("docs");
    let docs = docs.to_str().unwrap();

    ok(&lumen(
        root,
        &[
            "ingest",
            docs,
            "--collection",
            "private",
            "--policy",
            "no_llm",
        ],
    )
    .await);
    let asked = lumen(
        root,
        &["ask", QUESTION, "--collection", "private", "--json"],
    )
    .await;
    assert_eq!(generator(&ok(&asked)), "extractive (no_llm)");

    let forced = lumen(
        root,
        &[
            "ask",
            QUESTION,
            "--collection",
            "private",
            "--provider",
            "recorder",
        ],
    )
    .await;
    assert!(!forced.status.success());
    assert!(String::from_utf8_lossy(&forced.stderr).contains("no LLM may read"));

    ok(&lumen(root, &["ingest", docs, "--collection", "open"]).await);
    let global = lumen(
        root,
        &[
            "--no-llm",
            "ask",
            QUESTION,
            "--collection",
            "open",
            "--json",
        ],
    )
    .await;
    assert_eq!(generator(&ok(&global)), "extractive (no_llm)");
    assert_eq!(seen.load(Ordering::SeqCst), 0);

    let control = lumen(root, &["ask", QUESTION, "--collection", "open", "--json"]).await;
    assert_eq!(
        generator(&ok(&control)),
        "extractive (provider unavailable)"
    );
    assert!(seen.load(Ordering::SeqCst) > 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_judge_checker_reads_nothing_in_no_llm_mode() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (url, seen) = recording_llm().await;
    workspace(root, &url);
    let backend = root.join("models").join("backends").join("judge");
    std::fs::create_dir_all(&backend).unwrap();
    std::fs::write(
        backend.join("judge.json"),
        format!(
            "{{\"name\":\"judge\",\"provider\":{{\"name\":\"judge\",\"base_url\":\"{url}\",\"model\":\"m\",\"timeout_secs\":2}}}}"
        ),
    )
    .unwrap();
    std::fs::write(
        root.join("configs").join("pipelines").join("default.yaml"),
        "name: default\nembedder: hash-256\nrerank:\n  model: lexical\nverify:\n  model: judge\n",
    )
    .unwrap();
    let docs = root.join("docs");
    let docs = docs.to_str().unwrap();
    let verify = [
        "verify",
        "--backend",
        "judge",
        "--answer",
        "A reference may never outlive its value.",
        "--passage",
        DOC,
    ];

    ok(&lumen(
        root,
        &[
            "ingest",
            docs,
            "--collection",
            "private",
            "--policy",
            "no_llm",
        ],
    )
    .await);
    lumen(
        root,
        &["ask", QUESTION, "--collection", "private", "--json"],
    )
    .await;
    let refused = lumen(root, &[&["--no-llm"][..], &verify[..]].concat()).await;
    assert_eq!(refused.status.code(), Some(6));
    assert!(String::from_utf8_lossy(&refused.stderr).contains("no_llm"));
    assert_eq!(seen.load(Ordering::SeqCst), 0);

    lumen(root, &verify).await;
    assert!(seen.load(Ordering::SeqCst) > 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ask_exits_two_when_it_abstains_and_zero_when_it_answers() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (url, _) = recording_llm().await;
    workspace(root, &url);
    let docs = root.join("docs");
    ok(&lumen(
        root,
        &["ingest", docs.to_str().unwrap(), "--collection", "docs"],
    )
    .await);

    let answered = lumen(root, &["--no-llm", "ask", QUESTION, "--collection", "docs"]).await;
    assert!(!ok(&answered).trim().is_empty());

    let off_topic = "Which volcano erupted over Pompeii?";
    let abstained = lumen(
        root,
        &["--no-llm", "ask", off_topic, "--collection", "docs"],
    )
    .await;
    assert_eq!(abstained.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&abstained.stdout).starts_with("Not answered: "));

    let json = lumen(
        root,
        &[
            "--no-llm",
            "ask",
            off_topic,
            "--collection",
            "docs",
            "--json",
        ],
    )
    .await;
    assert_eq!(json.status.code(), Some(2));
    let events: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert!(
        events
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["status"] == "abstained")
    );
}
