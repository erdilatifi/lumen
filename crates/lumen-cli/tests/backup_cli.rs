use std::path::Path;
use std::process::{Command, Output};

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

fn lumen(root: &Path, data: &str, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_lumen"))
        .args(args)
        .current_dir(root)
        .env("LUMEN_DATA_DIR", root.join(data))
        .env("LUMEN_CONFIGS_DIR", root.join("configs"))
        .env("LUMEN_MODELS_DIR", root.join("models"))
        .env("LUMEN_PROFILE", "lite")
        .env("LUMEN_NO_LLM", "true")
        .env_remove("LUMEN_LLM_PROVIDER")
        .env_remove("LUMEN_PIPELINE")
        .output()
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
