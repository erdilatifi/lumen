use std::path::Path;
use std::process::{Command, Output};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::{Value, json};

async fn recording_proxy() -> (String, Arc<AtomicUsize>) {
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

fn pipeline(root: &Path, verify: &str) {
    let pipelines = root.join("configs").join("pipelines");
    std::fs::create_dir_all(&pipelines).unwrap();
    std::fs::write(
        pipelines.join("default.yaml"),
        format!("name: default\nembedder: hash-256\nrerank:\n  model: lexical\n{verify}"),
    )
    .unwrap();
    std::fs::create_dir_all(root.join("models")).unwrap();
}

fn workspace(root: &Path, verifier: &str) {
    pipeline(root, &format!("verify:\n  model: {verifier}\n"));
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

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

const PASSAGE: &str = "The cache is flushed when the server stops.";

#[tokio::test]
async fn lexical_verify_makes_no_request() {
    let dir = tempfile::tempdir().unwrap();
    workspace(dir.path(), "lexical");
    let (proxy, seen) = recording_proxy().await;
    let rows = [
        json!({"format": "lumen-verify/0.1", "id": "a", "answer": "The cache is flushed when the server stops.", "passages": [PASSAGE]}),
        json!({"user_input": "q", "response": "The moon is made of cheese.", "retrieved_contexts": [PASSAGE]}),
        json!({"input": "q", "actual_output": "The cache is flushed when the server stops.", "retrieval_context": [PASSAGE]}),
    ];
    let input: String = rows.iter().map(|r| format!("{r}\n")).collect();
    let output = lumen(dir.path(), &proxy, &["verify", "-"], Some(&input)).await;
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let reports: Vec<Value> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let statuses: Vec<&str> = reports
        .iter()
        .map(|r| r["status"].as_str().unwrap())
        .collect();
    assert_eq!(statuses, ["supported", "unsupported", "supported"]);
    assert_eq!(reports[0]["id"], "a");
    assert_eq!(reports[0]["verifier"]["backend"], "lexical");
    assert!(
        stderr(&output).contains("sentences/s"),
        "{}",
        stderr(&output)
    );
    let failing = lumen(
        dir.path(),
        &proxy,
        &["verify", "-", "--fail-on", "unsupported>0"],
        Some(&input),
    )
    .await;
    assert_eq!(failing.status.code(), Some(1), "{}", stderr(&failing));
    let table = lumen(
        dir.path(),
        &proxy,
        &[
            "verify",
            "--answer",
            "The cache is flushed when the server stops.",
            "--passage",
            PASSAGE,
        ],
        None,
    )
    .await;
    assert_eq!(table.status.code(), Some(0), "{}", stderr(&table));
    assert!(String::from_utf8_lossy(&table.stdout).contains("status: supported"));
    assert_eq!(seen.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn input_errors_exit_two_before_any_check() {
    let dir = tempfile::tempdir().unwrap();
    workspace(dir.path(), "lexical");
    let (proxy, seen) = recording_proxy().await;
    let input = format!(
        "{}\n{}\n",
        json!({"format": "lumen-verify/0.1", "answer": "A b c.", "passages": [PASSAGE]}),
        json!({"text": "neither shape"}),
    );
    let output = lumen(dir.path(), &proxy, &["verify", "-"], Some(&input)).await;
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    assert!(output.stdout.is_empty());
    let problem: Value = serde_json::from_str(stderr(&output).lines().last().unwrap()).unwrap();
    assert_eq!(problem["type"], "/problems/verify/invalid-request");
    assert!(problem["detail"].as_str().unwrap().starts_with("line 2:"));
    assert_eq!(seen.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn missing_model_exits_three_without_a_download() {
    let dir = tempfile::tempdir().unwrap();
    workspace(dir.path(), "nli-deberta-v3-xsmall");
    let (proxy, seen) = recording_proxy().await;
    let output = lumen(
        dir.path(),
        &proxy,
        &[
            "verify",
            "--answer",
            "The cache is flushed.",
            "--passage",
            PASSAGE,
        ],
        None,
    )
    .await;
    assert_eq!(output.status.code(), Some(3), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("lumen pull nli-deberta-v3-xsmall"),
        "{}",
        stderr(&output)
    );
    assert_eq!(seen.load(Ordering::SeqCst), 0);
    let models = std::fs::read_dir(dir.path().join("models"))
        .unwrap()
        .count();
    assert_eq!(models, 0);
}

#[tokio::test]
async fn exact_assurance_needs_no_model() {
    let dir = tempfile::tempdir().unwrap();
    workspace(dir.path(), "nli-deberta-v3-xsmall");
    let (proxy, seen) = recording_proxy().await;
    let answer = "The cache is flushed when the server stops. The moon is cheese.";
    let passage = "The cache is flushed when the server stops.";
    let base = [
        "verify",
        "--answer",
        answer,
        "--passage",
        passage,
        "--assurance",
        "exact",
    ];
    let output = lumen(dir.path(), &proxy, &[&base[..], &["--json"]].concat(), None).await;
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["status"], "partial");
    assert_eq!(report["verifier"]["assurance"], "exact");
    assert_eq!(report["sentences"][0]["verdict"], "supported");
    let output = lumen(dir.path(), &proxy, &base, None).await;
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(
        String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n"),
        "The cache is flushed when the server stops.\n[unverified] The moon is cheese.\nstatus: partial\n"
    );
    assert_eq!(seen.load(Ordering::SeqCst), 0);
    assert_eq!(
        std::fs::read_dir(dir.path().join("models"))
            .unwrap()
            .count(),
        0
    );
}

#[tokio::test]
async fn high_assurance_refuses_when_the_cascade_model_is_missing() {
    let dir = tempfile::tempdir().unwrap();
    pipeline(
        dir.path(),
        "verify:\n  model: lexical\n  cascade:\n    model: nli-deberta-v3-small\n    low: 0.0\n    high: 1.01\n",
    );
    let (proxy, seen) = recording_proxy().await;
    let args = [
        "verify",
        "--answer",
        "The cache is flushed when the server stops.",
        "--passage",
        PASSAGE,
        "--assurance",
        "high",
    ];
    let output = lumen(dir.path(), &proxy, &args, None).await;
    assert_eq!(output.status.code(), Some(3), "{}", stderr(&output));
    let text = stderr(&output);
    assert!(
        text.contains("/problems/verify/backend-unavailable"),
        "{text}"
    );
    assert!(text.contains("lumen pull nli-deberta-v3-small"), "{text}");
    let output = lumen(dir.path(), &proxy, &args[..5], None).await;
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(seen.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn stats_ltt_walks_the_grid_and_stops_at_the_first_failure() {
    let dir = tempfile::tempdir().unwrap();
    workspace(dir.path(), "lexical");
    let (proxy, seen) = recording_proxy().await;
    let row = |support: f64, flagged: bool| {
        json!({"sentences": [{"support": support, "flagged": flagged}]}).to_string()
    };
    let rows = [
        row(0.9, false),
        row(0.9, false),
        row(0.9, false),
        row(0.6, true),
    ];
    let answers = dir.path().join("answers.jsonl");
    std::fs::write(&answers, rows.join("\n")).unwrap();
    let path = answers.to_str().unwrap();
    let base = [
        "stats", "ltt", path, "--target", "0.5", "--delta", "0.2", "--grid",
    ];
    let output = lumen(
        dir.path(),
        &proxy,
        &[&base[..], &["0.8,0.5,0.3"]].concat(),
        None,
    )
    .await;
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let body: Value = serde_json::from_slice(&output.stdout).unwrap();
    let steps = body["steps"].as_array().unwrap();
    assert_eq!(steps.len(), 2);
    assert_eq!(
        (steps[0]["released"].as_u64(), steps[0]["errors"].as_u64()),
        (Some(3), Some(0))
    );
    assert_eq!(steps[0]["passed"], true);
    let upper = steps[0]["upper"].as_f64().unwrap();
    assert!(
        (upper - (1.0 - 0.2_f64.powf(1.0 / 3.0))).abs() < 1e-6,
        "{upper}"
    );
    assert_eq!(
        (steps[1]["released"].as_u64(), steps[1]["errors"].as_u64()),
        (Some(4), Some(1))
    );
    assert_eq!(steps[1]["passed"], false);
    assert_eq!(body["chosen"].as_f64(), Some(0.8));
    let output = lumen(
        dir.path(),
        &proxy,
        &[&base[..], &["0.5,0.8"]].concat(),
        None,
    )
    .await;
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    assert_eq!(seen.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn stdio_answers_each_line_and_survives_a_bad_one() {
    let dir = tempfile::tempdir().unwrap();
    workspace(dir.path(), "lexical");
    let (proxy, seen) = recording_proxy().await;
    let good =
        json!({"format": "lumen-verify/0.1", "id": "a", "answer": PASSAGE, "passages": [PASSAGE]});
    let other = json!({"format": "lumen-verify/0.1", "id": "b", "answer": "The moon is made of cheese.", "passages": [PASSAGE]});
    let input = format!("{good}\nnot json\n\n{other}\n");
    let output = lumen(dir.path(), &proxy, &["verify", "--stdio"], Some(&input)).await;
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let lines: Vec<Value> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0]["id"], "a");
    assert_eq!(lines[0]["status"], "supported");
    assert_eq!(lines[1]["error"]["kind"], "verify/invalid-request");
    assert_eq!(lines[2]["id"], "b");
    assert_eq!(lines[2]["status"], "unsupported");
    assert_eq!(seen.load(Ordering::SeqCst), 0);
}

#[test]
fn stdio_answers_a_line_that_is_not_utf8_and_keeps_serving() {
    use std::io::Write;
    let dir = tempfile::tempdir().unwrap();
    workspace(dir.path(), "lexical");
    let mut child = Command::new(env!("CARGO_BIN_EXE_lumen"))
        .args(["verify", "--stdio"])
        .current_dir(dir.path())
        .env("LUMEN_DATA_DIR", dir.path().join("data"))
        .env("LUMEN_CONFIGS_DIR", dir.path().join("configs"))
        .env("LUMEN_MODELS_DIR", dir.path().join("models"))
        .env_remove("LUMEN_PIPELINE")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(b"caf\xe9\n{}\n").unwrap();
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(0));
    let replies = String::from_utf8(output.stdout).unwrap();
    let kinds: Vec<Value> = replies
        .lines()
        .map(|l| serde_json::from_str::<Value>(l).unwrap()["error"]["kind"].clone())
        .collect();
    assert_eq!(kinds, ["verify/invalid-request", "verify/invalid-request"]);
}

#[tokio::test]
async fn pull_does_not_report_a_damaged_model_as_present() {
    let dir = tempfile::tempdir().unwrap();
    workspace(dir.path(), "nli-deberta-v3-xsmall");
    let folder = dir.path().join("models").join("nli-deberta-v3-xsmall");
    std::fs::create_dir_all(&folder).unwrap();
    let names = ["model.onnx", "tokenizer.json", "config.json"];
    for name in names {
        std::fs::write(folder.join(name), b"damaged").unwrap();
    }
    let (proxy, seen) = recording_proxy().await;
    let output = lumen(dir.path(), &proxy, &["pull", "nli-deberta-v3-xsmall"], None).await;
    assert!(!output.status.success());
    assert!(
        stderr(&output).contains("is damaged and was not replaced"),
        "{}",
        stderr(&output)
    );
    assert!(seen.load(Ordering::SeqCst) > 0);
    for name in names {
        assert_eq!(std::fs::read(folder.join(name)).unwrap(), b"damaged");
    }
}
