use std::process::Command;

use serde_json::{Value, json};

fn run(args: &[&str]) -> (bool, Value, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_lumen"))
        .args(args)
        .output()
        .unwrap();
    let body = serde_json::from_slice(&out.stdout).unwrap_or(Value::Null);
    (
        out.status.success(),
        body,
        String::from_utf8_lossy(&out.stderr).to_string(),
    )
}

#[test]
fn fit_reports_decisions_reliabilities_and_agreement() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fit.json");
    let strong = json!({"tp": 400, "fn": 0, "tn": 400, "fp": 0, "natural": 60});
    let input = json!({
        "items": [
            {"group": 0, "audit": true, "champion_supported": false},
            {"group": 0, "audit": true, "champion_supported": true}
        ],
        "votes": [
            {"item": 0, "labeller": 0, "supported": true},
            {"item": 0, "labeller": 1, "supported": true},
            {"item": 1, "labeller": 0, "supported": false}
        ],
        "controls": [strong.clone(), strong]
    });
    std::fs::write(&path, input.to_string()).unwrap();
    let (ok, body, err) = run(&["learn", "fit", path.to_str().unwrap()]);
    assert!(ok, "{err}");
    assert_eq!(body["decisions"][0]["status"], "trusted");
    assert_eq!(body["decisions"][0]["supported"], true);
    assert_eq!(body["decisions"][1]["supported"], false);
    assert_eq!(body["agreement"]["doubly_labelled"], 1);
    assert_eq!(body["active_labellers"], 2);
    assert_eq!(body["reliability"].as_array().unwrap().len(), 2);
}

#[test]
fn fit_rejects_a_vote_for_an_unknown_labeller() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bad.json");
    let input = json!({
        "items": [{"group": 0, "audit": true}],
        "votes": [{"item": 0, "labeller": 3, "supported": true}],
        "controls": [{"tp": 1}]
    });
    std::fs::write(&path, input.to_string()).unwrap();
    let (ok, _, err) = run(&["learn", "fit", path.to_str().unwrap()]);
    assert!(!ok);
    assert!(err.contains("labeller"), "{err}");
}

#[test]
fn estimate_prints_both_estimators() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("units.jsonl");
    let rows: Vec<String> = (0..200)
        .map(|i| {
            let audit = i % 10 == 0;
            json!({
                "audit_p": 0.1, "active_p": 0.0, "audit_drawn": audit,
                "label": if audit { json!(f64::from(i % 20 == 0)) } else { Value::Null },
                "prediction": if i % 20 == 0 { 0.8 } else { 0.2 }
            })
            .to_string()
        })
        .collect();
    std::fs::write(&path, rows.join("\n")).unwrap();
    let (ok, body, err) = run(&["learn", "estimate", path.to_str().unwrap()]);
    assert!(ok, "{err}");
    assert_eq!(body["audit_only"]["population"], 200);
    assert_eq!(body["audit_only"]["labelled"], 20);
    let estimate = body["audit_only"]["estimate"].as_f64().unwrap();
    assert!((estimate - 0.5).abs() < 1e-9);
    assert!(body["active_inference"]["std_error"].as_f64().unwrap() >= 0.0);
}
