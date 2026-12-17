use std::path::Path;
use std::process::Command;

use serde_json::Value;

fn lumen(root: &Path, args: &[&str], env: &[(&str, &str)]) -> std::process::Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_lumen"));
    command.args(args).current_dir(root);
    for variable in ["LUMEN_PROFILE", "LUMEN_ACCEL", "LUMEN_CONFIG"] {
        command.env_remove(variable);
    }
    command.envs(env.iter().copied());
    command.output().unwrap()
}

fn report(root: &Path, args: &[&str], env: &[(&str, &str)]) -> Value {
    let output = lumen(root, args, env);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn profile_json_roundtrip() {
    let root = tempfile::tempdir().unwrap();
    let value = report(
        root.path(),
        &["profile", "--json"],
        &[("LUMEN_PROFILE", "lite")],
    );
    let text = serde_json::to_string(&value).unwrap();
    assert_eq!(serde_json::from_str::<Value>(&text).unwrap(), value);
    for key in [
        "profile",
        "source",
        "accelerator",
        "effective_class",
        "envelope",
        "base",
        "settings",
    ] {
        assert!(value.get(key).is_some(), "missing {key}");
    }
    assert_eq!(value["profile"], "lite");
    assert_eq!(value["source"], "env");
    assert_eq!(value["effective_class"], "lite");
    assert_eq!(value["envelope"]["ram_mb"], 5800);
    assert_eq!(value["envelope"]["cpus"], 4);
    assert_eq!(value["envelope"]["trigger_tokens"], 3);
    assert_eq!(value["base"]["id"], "xsmall");
    assert_eq!(value["base"]["licence"], "shipped");
    assert_eq!(value["accelerator"]["kind"], "none");
}

#[test]
fn a_forced_profile_sets_the_envelope_and_a_missing_gpu_falls_back_to_cpu() {
    let root = tempfile::tempdir().unwrap();
    let value = report(
        root.path(),
        &["profile", "--json"],
        &[("LUMEN_ACCEL", "cuda"), ("LUMEN_PROFILE", "workstation")],
    );
    assert_eq!(value["profile"], "workstation");
    assert_eq!(value["envelope"]["base"], "base");
    assert_eq!(value["envelope"]["candidates"], 3);
    assert_eq!(value["accelerator"]["source"], "env");
    assert_eq!(value["effective_class"], "workstation");
    let flagged = report(
        root.path(),
        &["--accel", "none", "profile", "--json"],
        &[("LUMEN_ACCEL", "cuda")],
    );
    assert_eq!(flagged["accelerator"]["kind"], "none");
    assert_eq!(flagged["accelerator"]["source"], "flag");
}

#[test]
fn an_invalid_accel_variable_is_ignored_with_a_message() {
    let root = tempfile::tempdir().unwrap();
    let output = lumen(
        root.path(),
        &["profile", "--json"],
        &[("LUMEN_ACCEL", "rocm")],
    );
    assert!(output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("ignoring LUMEN_ACCEL=rocm"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["accelerator"]["source"], "auto");
}

#[test]
fn capped_script_matches_the_envelopes() {
    let root = tempfile::tempdir().unwrap();
    let script = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../benchmarks/capeval/capped.sh"),
    )
    .unwrap();
    for tier in ["lite", "standard", "workstation", "server"] {
        let value = report(root.path(), &["--profile", tier, "profile", "--json"], &[]);
        let ram = value["envelope"]["ram_mb"].as_u64().unwrap();
        let cpus = value["envelope"]["cpus"].as_u64().unwrap();
        let line = format!("{tier}) memory={ram}M; cpus=0-{} ;;", cpus - 1);
        assert!(script.contains(&line), "capped.sh lacks `{line}`");
    }
}
