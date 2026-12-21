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

fn banded_input(bands: bool) -> Value {
    let easy = json!({"tp": 300, "fn": 0, "tn": 300, "fp": 0});
    let mid = json!({"tp": 50, "fn": 5, "tn": 50, "fp": 5});
    let hard = json!({"tp": 30, "fn": 10, "tn": 30, "fp": 10});
    let controls = |n: u64| {
        let mut c = json!({"tp": 380, "fn": 15, "tn": 380, "fp": 15, "natural": n});
        if bands {
            c["bands"] = json!([easy.clone(), mid.clone(), hard.clone()]);
        }
        c
    };
    let mut items = vec![
        json!({"group": 0, "audit": true}),
        json!({"group": 0, "audit": true}),
    ];
    if bands {
        items[0]["band"] = json!(0);
        items[1]["band"] = json!(2);
    }
    json!({
        "items": items,
        "votes": [
            {"item": 0, "labeller": 0, "supported": true},
            {"item": 1, "labeller": 0, "supported": true}
        ],
        "controls": [controls(60), controls(60)]
    })
}

#[test]
fn fit_without_bands_keeps_its_old_output_and_with_bands_adds_optional_fields() {
    let dir = tempfile::tempdir().unwrap();
    let write = |name: &str, body: &Value| {
        let path = dir.path().join(name);
        std::fs::write(&path, body.to_string()).unwrap();
        path
    };
    let plain = write("plain.json", &banded_input(false));
    let (ok, old, err) = run(&["learn", "fit", plain.to_str().unwrap()]);
    assert!(ok, "{err}");
    assert!(old.get("banded").is_none());
    assert!(old["reliability"][0].get("bands").is_none());
    let mut with_null_band = banded_input(false);
    with_null_band["items"][0]["band"] = Value::Null;
    let nulls = write("nulls.json", &with_null_band);
    let (ok, same, err) = run(&["learn", "fit", nulls.to_str().unwrap()]);
    assert!(ok, "{err}");
    assert_eq!(old, same);
    let banded = write("banded.json", &banded_input(true));
    let (ok, new, err) = run(&["learn", "fit", banded.to_str().unwrap()]);
    assert!(ok, "{err}");
    assert_eq!(new["banded"], true);
    let bands = new["reliability"][0]["bands"].as_array().unwrap();
    assert_eq!(bands.len(), 3);
    assert!(
        bands[0]["weight_sensitivity"].as_f64().unwrap()
            > bands[2]["weight_sensitivity"].as_f64().unwrap()
    );
    assert_eq!(new["decisions"][0]["status"], "trusted");
    assert_eq!(new["decisions"][1]["status"], "pending");
    assert_eq!(old["decisions"][1]["status"], "trusted");
}

#[test]
fn fit_rejects_more_bands_than_exist() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("many.json");
    let input = json!({
        "items": [{"group": 0, "audit": true, "band": 0}],
        "controls": [{"bands": [{"tp": 1}, {"tp": 1}, {"tp": 1}, {"tp": 1}]}]
    });
    std::fs::write(&path, input.to_string()).unwrap();
    let (ok, _, err) = run(&["learn", "fit", path.to_str().unwrap()]);
    assert!(!ok);
    assert!(err.contains("bands"), "{err}");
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

#[test]
fn recipe_stages_the_shipped_file_lists_it_and_refuses_a_bad_one() {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    drop(lumen_store::Store::open(&data.join("lumen.db")).unwrap());
    let shipped = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../benchmarks/results/recipe/linux-recipe.json"
    );
    let bad = root.path().join("bad.json");
    std::fs::write(&bad, r#"{"format": "lumen-recipe/2"}"#).unwrap();
    let lumen = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_lumen"))
            .args(["learn", "recipe"])
            .args(args)
            .env("LUMEN_DATA_DIR", &data)
            .env("LUMEN_CONFIGS_DIR", root.path().join("configs"))
            .env("LUMEN_PROFILE", "lite")
            .env("LUMEN_NO_LLM", "true")
            .output()
            .unwrap()
    };
    let staged = lumen(&[shipped]);
    assert!(
        staged.status.success(),
        "{}",
        String::from_utf8_lossy(&staged.stderr)
    );
    let staged: Value = serde_json::from_slice(&staged.stdout).unwrap();
    let id = staged["staged"].as_str().unwrap();
    let listed: Value = serde_json::from_slice(&lumen(&[]).stdout).unwrap();
    assert_eq!(listed["champion"], Value::Null);
    assert_eq!(listed["recipes"][0]["id"], id);
    assert_eq!(listed["recipes"][0]["status"], "shadow");
    let again = lumen(&[shipped]);
    assert_eq!(again.status.code(), Some(2));
    let refused = lumen(&[bad.to_str().unwrap()]);
    assert_eq!(refused.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&refused.stderr).contains("not a recipe"));
}

const MARKER: &str = "zzmarker";

fn failing_deployment(dir: &std::path::Path) {
    let store = lumen_store::Store::open(&dir.join("lumen.db")).unwrap();
    let collection = store
        .create_collection(
            &format!("{MARKER}-collection"),
            lumen_core::types::LlmPolicy::default(),
        )
        .unwrap();
    let trace: lumen_store::TraceRecord = serde_json::from_value(json!({
        "id": format!("{MARKER}-trace"), "collection_id": collection.id, "index_id": null,
        "kind": "answer", "origin": "api", "query": format!("{MARKER} query"),
        "answer": format!("{MARKER} answer"), "abstained": true, "confidence": null,
        "coverage": null, "top_score": null, "generator": null,
        "timings": lumen_core::events::StageTimings::default(), "hits": [], "sources": [],
        "claims": [], "abstain": { "reason": "no_evidence", "message": MARKER },
        "status": null, "shown_answer": null, "created_at": 1
    }))
    .unwrap();
    let claim = lumen_store::ClaimRecord::new(
        lumen_store::ClaimDraft {
            trace_id: trace.id.clone(),
            collection_id: Some(collection.id),
            sentence_index: 0,
            claim_text: format!("{MARKER} claim"),
            evidence: vec![lumen_store::ClaimEvidence::new(MARKER, None, 0, 8, MARKER)],
            verdict: "unsupported".into(),
            score: 0.1,
            scores: json!({}),
            model_id: "m".into(),
            backend: "fast".into(),
            probability: 0.1,
            disagreement: false,
            created_at: 1,
        },
        &lumen_store::Sampling::default(),
    );
    store
        .insert_trace_with_claims(&trace, std::slice::from_ref(&claim))
        .unwrap();
    store.close().unwrap();
}

fn failures(dir: &std::path::Path) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_lumen"))
        .args(["learn", "failures", "--data-dir", dir.to_str().unwrap()])
        .output()
        .unwrap()
}

fn read_keeping_sqlite_locks(path: &std::path::Path) -> Option<Vec<u8>> {
    if cfg!(unix) {
        let out = Command::new("cat").arg(path).output().unwrap();
        out.status.success().then_some(out.stdout)
    } else {
        std::fs::read(path).ok()
    }
}

fn database_files(dir: &std::path::Path) -> Vec<Option<Vec<u8>>> {
    ["lumen.db", "lumen.db-wal", "lumen.db-shm"]
        .iter()
        .map(|name| read_keeping_sqlite_locks(&dir.join(name)))
        .collect()
}

const WAL_INDEX_READ_MARKS: std::ops::Range<usize> = 100..120;

fn without_read_marks(mut files: Vec<Option<Vec<u8>>>) -> Vec<Option<Vec<u8>>> {
    files[2].as_mut().unwrap()[WAL_INDEX_READ_MARKS].fill(0);
    files
}

fn leaves_are_integers(value: &Value) -> bool {
    match value {
        Value::Object(map) => map.values().all(leaves_are_integers),
        other => other.is_u64(),
    }
}

#[test]
fn learn_failures_prints_no_text() {
    let dir = tempfile::tempdir().unwrap();
    failing_deployment(dir.path());
    let out = failures(dir.path());
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(!text.contains(MARKER), "{text}");
    let body: Value = serde_json::from_str(&text).unwrap();
    assert!(leaves_are_integers(&body), "{body}");
    assert_eq!(body["rejected_claims"]["unlabelled"], 1);
    assert_eq!(body["abstentions"]["no_evidence"], 1);
    assert_eq!(body["routed"]["checker"], 0);
}

#[test]
fn learn_failures_leaves_the_database_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    failing_deployment(dir.path());
    let closed = database_files(dir.path());
    assert!(failures(dir.path()).status.success());
    let after = database_files(dir.path());
    assert_eq!(after[0], closed[0]);
    assert!(after[1].as_ref().is_none_or(|wal| wal.is_empty()));

    let server = lumen_store::Store::open(&dir.path().join("lumen.db")).unwrap();
    server
        .create_collection("second", lumen_core::types::LlmPolicy::default())
        .unwrap();
    let running = database_files(dir.path());
    assert!(running[1].as_ref().is_some_and(|wal| !wal.is_empty()));
    assert!(failures(dir.path()).status.success());
    assert_eq!(
        without_read_marks(database_files(dir.path())),
        without_read_marks(running)
    );
    server.close().unwrap();

    {
        let dir = tempfile::tempdir().unwrap();
        failing_deployment(dir.path());
        let db = dir.path().join("lumen.db");
        let before = std::fs::read(&db).unwrap();
        let writable = std::fs::metadata(&db).unwrap().permissions();
        let mut read_only = writable.clone();
        read_only.set_readonly(true);
        std::fs::set_permissions(&db, read_only).unwrap();
        let out = failures(dir.path());
        std::fs::set_permissions(&db, writable).unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(std::fs::read(&db).unwrap(), before);
    }
}

#[test]
fn learn_failures_rejects_an_old_schema() {
    let dir = tempfile::tempdir().unwrap();
    failing_deployment(dir.path());
    let db = dir.path().join("lumen.db");
    let mut bytes = std::fs::read(&db).unwrap();
    bytes[60..64].copy_from_slice(&2u32.to_be_bytes());
    std::fs::write(&db, bytes).unwrap();
    let out = failures(dir.path());
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("run lumen serve once"));
}
