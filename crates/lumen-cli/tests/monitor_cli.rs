use std::path::Path;
use std::process::{Command, Output};

use lumen_certify::{
    CERTIFICATE_FILE, Key, KeyEntry, MONITOR_FILE, Monitor, Preset, RunDir, Trial, read_json,
    run_trial, write_json,
};

fn trial(unsupported: f64, seed: u64) -> Trial {
    Trial {
        preset: Preset::named("certified").expect("preset"),
        answers: 1000,
        unsupported,
        misses: [0.0, 0.0],
        seed,
    }
}

fn batch(root: &Path, unsupported: f64, seed: u64) {
    run_trial(root, &trial(unsupported, seed)).expect("batch");
    let path = RunDir::new(root).path("key.json");
    let mut key: Key = read_json(&path).expect("key");
    for entry in &mut key.entries {
        match entry {
            KeyEntry::Answer { request, .. } | KeyEntry::Control { request, .. } => {
                *request = format!("stream-{seed}-{request}");
            }
        }
    }
    write_json(&path, &key).expect("write key");
}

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

fn stdout(output: &Output) -> String {
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn status(root: &Path, run: &Path) -> String {
    stdout(&lumen(
        root,
        &["certify", "status", &run.display().to_string()],
    ))
}

#[test]
fn certify_status_reports_unmonitored_healthy_and_alarm() {
    let root = tempfile::tempdir().expect("tempdir");
    let healthy = root.path().join("healthy");
    let alarmed = root.path().join("alarmed");
    for run in [&healthy, &alarmed] {
        run_trial(run, &trial(0.0, 11)).expect("trial");
        assert!(status(root.path(), run).contains("monitor: unmonitored (no monitor.json)"));
        let init = lumen(
            root.path(),
            &[
                "certify",
                "monitor",
                "init",
                &run.display().to_string(),
                "--label-rate",
                "100",
            ],
        );
        assert!(stdout(&init).contains("days at 100 labels per day"));
        assert!(status(root.path(), run).contains("monitor: unmonitored (no labels yet)"));
    }
    let good = root.path().join("good-batch");
    let bad = root.path().join("bad-batch");
    batch(&good, 0.0, 21);
    batch(&bad, 0.5, 61);
    let add = |run: &Path, stream: &Path| {
        stdout(&lumen(
            root.path(),
            &[
                "certify",
                "monitor",
                "add",
                &run.display().to_string(),
                &stream.display().to_string(),
            ],
        ))
    };
    assert!(add(&healthy, &good).contains("monitor: healthy (labels "));
    assert!(status(root.path(), &healthy).contains("monitor: healthy (labels "));
    assert!(add(&alarmed, &bad).contains("monitor: alarm (at label "));
    assert!(status(root.path(), &alarmed).contains("monitor: alarm (at label "));
}

#[test]
fn a_monitor_bound_to_another_certificate_is_refused() {
    let root = tempfile::tempdir().expect("tempdir");
    let run = root.path().join("run");
    run_trial(&run, &trial(0.0, 11)).expect("trial");
    let dir = RunDir::new(&run);
    let certificate =
        lumen_certify::CertificateFile::load(&dir.path(CERTIFICATE_FILE)).expect("certificate");
    let mut monitor = Monitor::init(&certificate, 10.0, lumen_core::now_ms()).expect("init");
    monitor.certificate_sha256 = "0".repeat(64);
    monitor.save(&dir.path(MONITOR_FILE)).expect("save");
    std::fs::create_dir_all(root.path().join("models")).expect("models");

    let refused = lumen(
        root.path(),
        &["certify", "status", &run.display().to_string()],
    );
    assert_eq!(refused.status.code(), Some(2));

    let verify = lumen(
        root.path(),
        &[
            "verify",
            "--answer",
            "The cache is flushed when the server stops.",
            "--passage",
            "The cache is flushed when the server stops.",
            "--assurance",
            "exact",
            "--certificate",
            &dir.path(CERTIFICATE_FILE).display().to_string(),
            "--monitor",
            &dir.path(MONITOR_FILE).display().to_string(),
        ],
    );
    assert_eq!(verify.status.code(), Some(5));
    let stderr = String::from_utf8_lossy(&verify.stderr);
    assert!(stderr.contains("Certificate refused"), "{stderr}");
    assert_eq!(
        std::fs::read_dir(root.path().join("models"))
            .expect("models")
            .count(),
        0
    );
}
