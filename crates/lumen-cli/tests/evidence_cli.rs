use std::path::Path;
use std::process::{Command, Output};
use std::sync::Arc;

use lumen_certify::{CERTIFICATE_FILE, CertificateFile, Preset, RunDir, Trial, run_trial};
use lumen_core::lexical::LexicalVerifier;
use lumen_verify::{Checker, Limits, Request};
use serde_json::{Value, json};

const CREATED: &str = "2026-11-30T12:00:00.000Z";

fn lumen(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_lumen"))
        .args(args)
        .current_dir(root)
        .env("LUMEN_DATA_DIR", root.join("data"))
        .env("LUMEN_CONFIGS_DIR", root.join("configs"))
        .env("LUMEN_MODELS_DIR", root.join("models"))
        .env("LUMEN_PROFILE", "lite")
        .env_remove("LUMEN_PIPELINE")
        .output()
        .expect("run lumen")
}

fn request() -> Value {
    json!({
        "format": lumen_verify::FORMAT,
        "id": "req-1",
        "answer": "The borrow checker enforces ownership rules.",
        "passages": [
            {"id": "A", "text": "Intro. The borrow checker enforces ownership rules at compile time.", "source": "docs/borrow.md", "offset": 10}
        ]
    })
}

fn report(certificate: Option<&str>) -> Value {
    let request: Request = serde_json::from_value(request()).unwrap();
    let report = Checker::new(Arc::new(LexicalVerifier), None)
        .check(&request, &Limits::default())
        .unwrap()
        .report;
    let mut value = serde_json::to_value(report).unwrap();
    if let Some(sha256) = certificate {
        value["certificate"] = json!({
            "sha256": sha256,
            "preset": "certified",
            "alpha": 0.05,
            "delta": 0.05,
            "threshold": 0.5,
            "released": true
        });
    }
    value
}

fn write(root: &Path, name: &str, value: &Value) -> String {
    let path = root.join(name);
    std::fs::write(&path, serde_json::to_string(value).unwrap()).unwrap();
    path.display().to_string()
}

fn record(root: &Path, extra: &[&str], report_value: &Value) -> Output {
    let request = write(root, "request.json", &request());
    let report = write(root, "report.json", report_value);
    let mut args = vec![
        "evidence",
        "record",
        "--request",
        &request,
        "--report",
        &report,
        "--created-at",
        CREATED,
    ];
    args.extend_from_slice(extra);
    lumen(root, &args)
}

#[test]
fn record_writes_one_line_per_request() {
    let root = tempfile::tempdir().unwrap();
    let output = record(root.path(), &[], &report(None));
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8(output.stdout).unwrap();
    assert_eq!(text.lines().count(), 1);
    let record: Value = serde_json::from_str(text.trim()).unwrap();
    assert_eq!(record["format"], "lumen-evidence/0.1");
    assert_eq!(record["created_at"], CREATED);
    assert_eq!(record["sources"][0]["source"], "docs/borrow.md");
    let position = &record["claims"][0]["evidence"][0]["selector"][1];
    assert_eq!(position["start"], json!(17));
}

#[test]
fn certificate_must_match_the_record() {
    let root = tempfile::tempdir().unwrap();
    let run = root.path().join("run");
    run_trial(
        &run,
        &Trial {
            preset: Preset::named("certified").unwrap(),
            answers: 1000,
            unsupported: 0.0,
            misses: [0.0, 0.0],
            seed: 11,
        },
    )
    .unwrap();
    let path = RunDir::new(&run).path(CERTIFICATE_FILE);
    let sha256 = CertificateFile::load(&path).unwrap().certificate_sha256;
    let certificate = path.display().to_string();

    let output = record(
        root.path(),
        &["--certificate", &certificate],
        &report(Some(&sha256)),
    );
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let written: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(written["certificate"]["format"], "lumen-certificate/1");
    assert_eq!(written["certificate"]["sha256"], json!(sha256));

    let other = "0".repeat(64);
    let output = record(
        root.path(),
        &["--certificate", &certificate],
        &report(Some(&other)),
    );
    assert_eq!(output.status.code(), Some(2));
    let output = record(root.path(), &["--certificate", &certificate], &report(None));
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn mismatched_counts_and_bad_times_are_input_errors() {
    let root = tempfile::tempdir().unwrap();
    let both = format!(
        "{}\n{}\n",
        serde_json::to_string(&report(None)).unwrap(),
        serde_json::to_string(&report(None)).unwrap()
    );
    std::fs::write(root.path().join("two.jsonl"), both).unwrap();
    let request = write(root.path(), "request.json", &request());
    let two = root.path().join("two.jsonl").display().to_string();
    let output = lumen(
        root.path(),
        &[
            "evidence",
            "record",
            "--request",
            &request,
            "--report",
            &two,
        ],
    );
    assert_eq!(output.status.code(), Some(2));
    let one = write(root.path(), "report.json", &report(None));
    let output = lumen(
        root.path(),
        &[
            "evidence",
            "record",
            "--request",
            &request,
            "--report",
            &one,
            "--created-at",
            "yesterday",
        ],
    );
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("not an RFC 3339 time"));
}

#[test]
fn committed_example_is_reproduced() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas/examples");
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("evidence.jsonl");
    let output = lumen(
        dir.path(),
        &[
            "evidence",
            "record",
            "--request",
            examples.join("verify-request.json").to_str().unwrap(),
            "--report",
            examples.join("verify-report.json").to_str().unwrap(),
            "--created-at",
            CREATED,
            "--out",
            out.to_str().unwrap(),
        ],
    );
    assert!(output.status.success(), "{output:?}");
    let expected = std::fs::read_to_string(examples.join("evidence-0.1.json")).unwrap();
    assert_eq!(std::fs::read_to_string(out).unwrap(), expected);
}

fn written_record(root: &Path) -> String {
    let output = record(root, &[], &report(None));
    assert_eq!(output.status.code(), Some(0));
    let path = root.join("evidence.jsonl");
    std::fs::write(&path, &output.stdout).unwrap();
    path.display().to_string()
}

fn check(root: &Path, records: &str, extra: &[&str]) -> Output {
    let docs = root.join("tree").display().to_string();
    let mut args = vec!["evidence", "check", records, "--root", &docs];
    args.extend_from_slice(extra);
    lumen(root, &args)
}

#[test]
fn check_exits_zero_when_intact_and_one_when_stale() {
    let root = tempfile::tempdir().unwrap();
    let records = written_record(root.path());
    let file = root.path().join("tree/docs/borrow.md");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let text = "0123456789Intro. The borrow checker enforces ownership rules at compile time.";
    std::fs::write(&file, text).unwrap();

    let output = check(root.path(), &records, &["--json"]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["summary"]["verdicts"]["intact"], json!(1));
    assert_eq!(report["findings"][0]["verdict"], "intact");

    std::fs::write(&file, format!("New heading.\n{text}")).unwrap();
    let output = check(root.path(), &records, &[]);
    assert_eq!(output.status.code(), Some(1));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("moved"), "{stdout}");

    std::fs::remove_file(&file).unwrap();
    let output = check(root.path(), &records, &["--json"]);
    assert_eq!(output.status.code(), Some(1));
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["findings"][0]["verdict"], "missing");
}

#[test]
fn check_refuses_bad_records() {
    let root = tempfile::tempdir().unwrap();
    let bad = root.path().join("bad.jsonl");
    std::fs::write(&bad, "{\"format\": \"lumen-evidence/0.1\"}\n").unwrap();
    let output = check(root.path(), bad.to_str().unwrap(), &[]);
    assert_eq!(output.status.code(), Some(2));
    let absent = root.path().join("absent.jsonl");
    let output = check(root.path(), absent.to_str().unwrap(), &[]);
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn export_and_import_round_trip_through_files() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas/examples");
    let dir = tempfile::tempdir().unwrap();
    let trace = dir.path().join("trace.json");
    let back = dir.path().join("back.jsonl");
    let records = examples.join("evidence-0.1.json");
    let exported = lumen(
        dir.path(),
        &[
            "evidence",
            "export",
            records.to_str().unwrap(),
            "--otlp",
            trace.to_str().unwrap(),
        ],
    );
    assert!(exported.status.success(), "{exported:?}");
    let committed = std::fs::read_to_string(examples.join("otel-0.1.json")).unwrap();
    assert_eq!(std::fs::read_to_string(&trace).unwrap(), committed);
    let imported = lumen(
        dir.path(),
        &[
            "evidence",
            "import",
            trace.to_str().unwrap(),
            "--out",
            back.to_str().unwrap(),
        ],
    );
    assert!(imported.status.success(), "{imported:?}");
    assert_eq!(
        std::fs::read_to_string(back).unwrap(),
        std::fs::read_to_string(records).unwrap()
    );
}

#[test]
fn import_refuses_a_trace_that_is_not_lumen_otel() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "trace.json", &json!({"spans": []}));
    let output = lumen(dir.path(), &["evidence", "import", &path]);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("not an OTLP/JSON trace"));
}
