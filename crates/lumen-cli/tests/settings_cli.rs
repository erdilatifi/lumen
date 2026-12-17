use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;

const VARIABLES: [&str; 13] = [
    "LUMEN_PROFILE",
    "LUMEN_ACCEL",
    "LUMEN_DATA_DIR",
    "LUMEN_CONFIGS_DIR",
    "LUMEN_PIPELINE",
    "LUMEN_LLM_PROVIDER",
    "LUMEN_HOST",
    "LUMEN_CPU_BUDGET",
    "LUMEN_ONNX_THREADS",
    "LUMEN_CONFIG",
    "LUMEN_MODELS_DIR",
    "LUMEN_UPSTREAM_API_KEY",
    "LUMEN_PROXY_TOKEN",
];

fn command(root: &Path, args: &[&str], env: &[(&str, &str)]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_lumen"));
    command.args(args).current_dir(root);
    for variable in VARIABLES {
        command.env_remove(variable);
    }
    command.envs(env.iter().copied());
    command
}

fn lumen(root: &Path, args: &[&str], env: &[(&str, &str)]) -> Output {
    command(root, args, env).output().unwrap()
}

fn json(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout).unwrap_or_else(|_| {
        panic!(
            "not json: {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    })
}

fn source(report: &Value, key: &str) -> (String, String) {
    let row = report["keys"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["key"] == key)
        .unwrap();
    (
        row["value"].as_str().unwrap_or("-").to_string(),
        row["source"].as_str().unwrap().to_string(),
    )
}

fn pair(value: &str, source: &str) -> (String, String) {
    (value.to_string(), source.to_string())
}

#[test]
fn config_show_names_each_source_in_precedence_order() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(
        root.path().join("lumen.toml"),
        "profile = \"server\"\r\nhost = \"0.0.0.0\"\r\npipeline = \"code\"\r\ndata_dir = \"toml-data\"\r\n",
    )
    .unwrap();
    std::fs::write(
        root.path().join(".env"),
        "LUMEN_HOST=10.0.0.1\nLUMEN_LLM_PROVIDER=mock\nLUMEN_UPSTREAM_API_KEY=sk-secret-value\n",
    )
    .unwrap();
    let output = lumen(
        root.path(),
        &["--data-dir", "flag-data", "config", "show", "--json"],
        &[("LUMEN_PIPELINE", "default")],
    );
    assert!(output.status.success());
    let report = json(&output);
    assert_eq!(source(&report, "profile"), pair("server", "lumen.toml"));
    assert_eq!(source(&report, "host"), pair("0.0.0.0", "lumen.toml"));
    assert_eq!(source(&report, "pipeline"), pair("default", "env"));
    assert_eq!(source(&report, "data_dir"), pair("flag-data", "flag"));
    assert_eq!(source(&report, "llm_provider"), pair("mock", ".env"));
    assert_eq!(source(&report, "cpu_budget"), pair("-", "default"));
    let text = report.to_string();
    assert!(!text.contains("sk-secret-value"));
    let secret = &report["secrets"][0];
    assert_eq!(secret["variable"], "LUMEN_UPSTREAM_API_KEY");
    assert_eq!(secret["set"], true);
}

#[test]
fn profile_is_auto_without_any_setting() {
    let root = tempfile::tempdir().unwrap();
    let report = json(&lumen(root.path(), &["config", "show", "--json"], &[]));
    assert_eq!(source(&report, "profile").1, "auto");
    assert!(report["file"].is_null());
}

#[test]
fn bad_or_missing_config_files_exit_2_with_line_and_key() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("lumen.toml"), "\ncpu_budget = 0\n").unwrap();
    let output = lumen(root.path(), &["config", "show"], &[]);
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("line 2: key `cpu_budget`: must be between 1 and 256"),
        "{stderr}"
    );
    let output = lumen(
        root.path(),
        &["--config", "absent.toml", "config", "show"],
        &[],
    );
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("no such config file"));
}

#[test]
fn init_writes_a_preset_once() {
    let root = tempfile::tempdir().unwrap();
    assert!(
        lumen(root.path(), &["init", "--preset", "standard"], &[])
            .status
            .success()
    );
    let report = json(&lumen(root.path(), &["config", "show", "--json"], &[]));
    assert_eq!(source(&report, "profile"), pair("standard", "lumen.toml"));
    let again = lumen(root.path(), &["init", "--preset", "lite"], &[]);
    assert_eq!(again.status.code(), Some(2));
}

fn check<'a>(report: &'a Value, name: &str) -> &'a Value {
    report["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == name)
        .unwrap()
}

#[test]
fn doctor_fails_on_missing_weights_and_equal_proxy_secrets() {
    let root = tempfile::tempdir().unwrap();
    let pipelines = root.path().join("configs").join("pipelines");
    std::fs::create_dir_all(&pipelines).unwrap();
    std::fs::write(
        pipelines.join("default.yaml"),
        "verify:\n  enabled: true\n  model: nli-deberta-v3-xsmall\n",
    )
    .unwrap();
    std::fs::create_dir(root.path().join("models")).unwrap();
    let configs = root.path().join("configs");
    let models = root.path().join("models");
    let env = [
        ("LUMEN_CONFIGS_DIR", configs.to_str().unwrap()),
        ("LUMEN_MODELS_DIR", models.to_str().unwrap()),
        ("LUMEN_UPSTREAM_API_KEY", "same-secret"),
        ("LUMEN_PROXY_TOKEN", " same-secret "),
    ];
    let output = lumen(root.path(), &["doctor", "--json"], &env);
    assert_eq!(output.status.code(), Some(1));
    let report = json(&output);
    assert_eq!(report["ok"], false);
    let verifier = check(&report, "verifier");
    assert_eq!(verifier["status"], "fail");
    assert_eq!(verifier["fix"], "lumen pull nli-deberta-v3-xsmall");
    assert_eq!(check(&report, "proxy")["status"], "fail");
    assert_eq!(check(&report, "config")["status"], "ok");
    assert!(!report.to_string().contains("same-secret"));
}

#[test]
fn serve_listens_where_lumen_toml_and_dotenv_say() {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("data").display().to_string();
    let refused = |env: &[(&str, &str)]| {
        let log = root.path().join("serve.log");
        let mut child = command(
            root.path(),
            &["--data-dir", &data, "serve", "--port", "0"],
            env,
        )
        .stdout(Stdio::null())
        .stderr(std::fs::File::create(&log).unwrap())
        .spawn()
        .unwrap();
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            if let Some(status) = child.try_wait().unwrap() {
                assert!(!status.success());
                return std::fs::read_to_string(&log).unwrap();
            }
            if Instant::now() > deadline {
                child.kill().unwrap();
                child.wait().unwrap();
                panic!("serve kept running instead of refusing the host");
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    std::fs::write(root.path().join("lumen.toml"), "host = \"from toml\"\n").unwrap();
    assert!(refused(&[]).contains("cannot listen on `from toml`"));
    assert!(refused(&[("LUMEN_HOST", "from env")]).contains("cannot listen on `from env`"));
}

#[test]
fn ingest_refuses_a_collection_name_the_api_would_refuse() {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("data").display().to_string();
    let output = lumen(
        root.path(),
        &[
            "--data-dir",
            &data,
            "ingest",
            ".",
            "--collection",
            "my docs",
        ],
        &[],
    );
    assert!(!output.status.success());
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(said.contains("collection name `my docs` must be"), "{said}");
}

#[test]
fn settings_lists_accel() {
    let root = tempfile::tempdir().unwrap();
    let report = json(&lumen(root.path(), &["config", "show", "--json"], &[]));
    assert_eq!(source(&report, "accel"), pair("none", "auto"));
    std::fs::write(root.path().join("lumen.toml"), "accel = \"none\"\n").unwrap();
    let report = json(&lumen(root.path(), &["config", "show", "--json"], &[]));
    assert_eq!(source(&report, "accel"), pair("none", "lumen.toml"));
    let report = json(&lumen(
        root.path(),
        &["config", "show", "--json"],
        &[("LUMEN_ACCEL", "none")],
    ));
    assert_eq!(source(&report, "accel"), pair("none", "env"));
    let report = json(&lumen(
        root.path(),
        &["--accel", "none", "config", "show", "--json"],
        &[],
    ));
    assert_eq!(source(&report, "accel"), pair("none", "flag"));
    std::fs::write(root.path().join("lumen.toml"), "accel = \"rocm\"\n").unwrap();
    let output = lumen(root.path(), &["config", "show"], &[]);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("expected none or cuda"));
}
