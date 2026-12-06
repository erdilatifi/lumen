use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use serde_json::{Value, json};

fn lumen(root: &Path, args: &[&str], stdin: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_lumen"))
        .args(args)
        .current_dir(root)
        .env("LUMEN_DATA_DIR", root.join("data"))
        .env_remove("LUMEN_PROXY_TOKEN")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn check(root: &Path, request: &Value) -> (i32, Value) {
    let output = lumen(root, &["proxy", "check"], &request.to_string());
    let report = serde_json::from_slice(&output.stdout).unwrap_or(Value::Null);
    (output.status.code().unwrap(), report)
}

fn chat(messages: Value) -> Value {
    json!({ "model": "m", "messages": messages })
}

#[test]
fn proxy_check_exit_codes() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let passage = "The Eiffel Tower is 330 metres tall.";

    let (code, report) = check(
        root,
        &chat(json!([
            { "role": "system", "content": passage },
            { "role": "user", "content": "How tall is it?" }
        ])),
    );
    assert_eq!(code, 0, "{report}");
    assert_eq!(report["verify"], true);
    assert_eq!(report["evidence"]["system"], 1);
    assert_eq!(report["passages"][0]["chars"], passage.chars().count());

    let (code, report) = check(root, &chat(json!([{ "role": "user", "content": "hi" }])));
    assert_eq!(code, 10, "{report}");
    assert_eq!(report["reason"], "no_evidence");

    let mut multi = chat(json!([{ "role": "user", "content": "hi" }]));
    multi["n"] = json!(2);
    let (code, report) = check(root, &multi);
    assert_eq!(code, 11, "{report}");
    assert_eq!(report["reason"], "n_gt_1");

    let tagged = chat(
        json!([{ "role": "user", "content": format!("<context>{passage}</context> How tall?") }]),
    );
    let (code, report) = check(root, &tagged);
    assert_eq!(code, 0, "{report}");
    assert_eq!(report["evidence"]["context"], 1);
    assert_eq!(report["passages"][0]["id"], "context:1.1");

    let hi = chat(json!([{ "role": "user", "content": "hi" }])).to_string();
    let output = lumen(root, &["proxy", "check", "--evidence", "user"], &hi);
    assert_eq!(output.status.code(), Some(0));
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["passages"][0]["id"], "user:1.1");
    let output = lumen(
        root,
        &["proxy", "check", "--evidence", "tool"],
        &tagged.to_string(),
    );
    assert_eq!(output.status.code(), Some(10));
    let output = lumen(root, &["proxy", "check", "--evidence", "tool,bogus"], &hi);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("bogus"));

    let output = lumen(root, &["proxy", "check"], "not json");
    assert_eq!(output.status.code(), Some(2));
    let output = lumen(root, &["proxy", "check"], "{\"messages\": 1}");
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("messages"));

    let file = root.join("request.json");
    std::fs::write(
        &file,
        chat(json!([{ "role": "user", "content": "hi" }])).to_string(),
    )
    .unwrap();
    let output = lumen(
        root,
        &["proxy", "check", "--request", file.to_str().unwrap()],
        "",
    );
    assert_eq!(output.status.code(), Some(10));
}

#[test]
fn proxy_token_prints_and_rotates() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let token = |args: &[&str]| {
        let output = lumen(root, args, "");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap().trim().to_string()
    };
    let first = token(&["proxy", "token"]);
    assert!(first.len() >= 32);
    assert_eq!(token(&["proxy", "token"]), first);
    let stored = std::fs::read_to_string(root.join("data").join("proxy.token")).unwrap();
    assert_eq!(stored.trim(), first);
    let rotated = token(&["proxy", "token", "--rotate"]);
    assert_ne!(rotated, first);
    assert_eq!(token(&["proxy", "token"]), rotated);

    let output = Command::new(env!("CARGO_BIN_EXE_lumen"))
        .args(["proxy", "token", "--rotate"])
        .current_dir(root)
        .env("LUMEN_DATA_DIR", root.join("data"))
        .env("LUMEN_PROXY_TOKEN", "e".repeat(40))
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("LUMEN_PROXY_TOKEN"));
}

#[test]
fn proxy_serve_still_needs_upstream() {
    let dir = tempfile::tempdir().unwrap();
    let output = lumen(dir.path(), &["proxy"], "");
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("--upstream"));
}

#[test]
fn proxy_docs_state_evidence_is_untrusted() {
    let page = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/book/src/proxy.md");
    let text = std::fs::read_to_string(page).unwrap();
    let first_section = text.split("\n## ").nth(1).unwrap();
    assert!(first_section.contains(
        "checks that the answer follows from the evidence, not that the evidence is true"
    ));
    assert!(first_section.contains("--evidence tool,context"));
}
