use std::collections::HashSet;
use std::path::PathBuf;

use lumen_verify::contract::{CERTIFICATE_FORMAT, Record};
use lumen_verify::otel::{self, OTEL_VERSION, OtelError, SCOPE};
use serde_json::{Value, json};

fn examples() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../schemas/examples")
}

fn example() -> Record {
    let text = std::fs::read_to_string(examples().join("evidence-0.1.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

fn certified() -> Record {
    let mut value = serde_json::to_value(example()).unwrap();
    value["id"] = json!("example-2");
    value.as_object_mut().unwrap().remove("question");
    value["claims"][1]["probability"] = json!(0.9731);
    value["claims"][0]["reasons"] = json!(["low_margin", "not_checkable"]);
    value["sources"][2]["offset"] = json!(0);
    value["certificate"] = json!({
        "format": CERTIFICATE_FORMAT,
        "sha256": "ab".repeat(32),
        "preset": "certified",
        "alpha": 0.05,
        "delta": 0.1,
        "threshold": 0.62,
        "released": false,
        "monitor": {"state": "watching", "labels": 12, "e_value": 1.5}
    });
    serde_json::from_value(value).unwrap()
}

fn bare() -> Record {
    let mut value = serde_json::to_value(example()).unwrap();
    value["id"] = json!("example-3");
    value["sources"] = json!([]);
    value["claims"] = json!([]);
    value["verified_text"] = json!("");
    serde_json::from_value(value).unwrap()
}

fn bytes(records: &[Record]) -> Vec<String> {
    records
        .iter()
        .map(|r| serde_json::to_string(r).unwrap())
        .collect()
}

fn spans(otlp: &Value) -> &Vec<Value> {
    otlp["resourceSpans"][0]["scopeSpans"][0]["spans"]
        .as_array()
        .unwrap()
}

fn attribute<'a>(span: &'a Value, key: &str) -> &'a Value {
    span["attributes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["key"] == key)
        .map(|a| &a["value"])
        .unwrap_or_else(|| panic!("no attribute {key}"))
}

#[test]
fn records_round_trip_byte_for_byte() {
    let records = vec![example(), certified(), bare()];
    let imported = otel::import(&otel::export(&records)).unwrap();
    assert_eq!(bytes(&imported), bytes(&records));
}

#[test]
fn export_of_the_example_equals_the_committed_trace() {
    let committed = std::fs::read_to_string(examples().join("otel-0.1.json")).unwrap();
    let exported = serde_json::to_string(&otel::export(&[example()])).unwrap();
    assert_eq!(format!("{exported}\n"), committed);
}

#[test]
fn spans_follow_openinference_conventions() {
    let otlp = otel::export(&[example()]);
    let scope = &otlp["resourceSpans"][0]["scopeSpans"][0]["scope"];
    assert_eq!(scope, &json!({"name": SCOPE, "version": OTEL_VERSION}));
    let spans = spans(&otlp);
    let names: Vec<&str> = spans.iter().map(|s| s["name"].as_str().unwrap()).collect();
    assert_eq!(
        names,
        [
            "lumen.verify",
            "lumen.sources",
            "lumen.claim",
            "lumen.claim",
            "lumen.claim"
        ]
    );
    let kinds: Vec<&Value> = spans
        .iter()
        .map(|s| &attribute(s, "openinference.span.kind")["stringValue"])
        .collect();
    assert_eq!(
        kinds,
        [
            "GUARDRAIL",
            "RETRIEVER",
            "EVALUATOR",
            "EVALUATOR",
            "EVALUATOR"
        ]
    );
    let root = &spans[0];
    assert_eq!(
        attribute(root, "lumen.otel.version"),
        &json!({"stringValue": "0.1"})
    );
    assert_eq!(
        attribute(root, "lumen.evidence.format"),
        &json!({"stringValue": "lumen-evidence/0.1"})
    );
    assert_eq!(
        attribute(root, "output.value"),
        &json!({"stringValue": example().verified_text})
    );
    assert!(
        spans[1..]
            .iter()
            .all(|s| s["parentSpanId"] == root["spanId"])
    );
    assert_eq!(
        attribute(&spans[1], "retrieval.documents.2.document.id"),
        &json!({"stringValue": "p3"})
    );
    let claim = &spans[2];
    assert_eq!(
        attribute(claim, "lumen.claim.end"),
        &json!({"intValue": "41"})
    );
    assert_eq!(
        attribute(claim, "lumen.claim.score"),
        &json!({"doubleValue": 0.75})
    );
    assert_eq!(
        attribute(claim, "lumen.claim.reasons"),
        &json!({"arrayValue": {"values": [{"stringValue": "low_margin"}]}})
    );
    assert_eq!(
        attribute(claim, "lumen.evidence.0.start"),
        &json!({"intValue": "155"})
    );
    assert_eq!(root["startTimeUnixNano"], "1796040000000000000");
}

#[test]
fn ids_are_stable_and_distinct() {
    let records = vec![example(), certified()];
    let first = otel::export(&records);
    assert_eq!(first, otel::export(&records));
    let spans = spans(&first);
    let traces: HashSet<&str> = spans
        .iter()
        .map(|s| s["traceId"].as_str().unwrap())
        .collect();
    let ids: HashSet<&str> = spans
        .iter()
        .map(|s| s["spanId"].as_str().unwrap())
        .collect();
    assert_eq!(traces.len(), 2);
    assert_eq!(ids.len(), spans.len());
    assert!(
        traces
            .iter()
            .all(|t| t.len() == 32 && t.chars().all(|c| c.is_ascii_hexdigit()))
    );
    assert!(ids.iter().all(|i| i.len() == 16));
}

#[test]
fn an_unknown_version_is_refused() {
    let mut otlp = otel::export(&[example()]);
    let root = &mut otlp["resourceSpans"][0]["scopeSpans"][0]["spans"][0];
    let attributes = root["attributes"].as_array_mut().unwrap();
    let version = attributes
        .iter_mut()
        .find(|a| a["key"] == "lumen.otel.version")
        .unwrap();
    version["value"]["stringValue"] = json!("0.2");
    let error = otel::import(&otlp).unwrap_err();
    assert!(
        matches!(&error, OtelError::Version(v) if v == "0.2"),
        "{error}"
    );
}

#[test]
fn malformed_traces_are_errors() {
    assert!(matches!(otel::import(&json!({})), Err(OtelError::Shape(_))));
    let mut otlp = otel::export(&[example()]);
    let root = &mut otlp["resourceSpans"][0]["scopeSpans"][0]["spans"][0];
    root["attributes"]
        .as_array_mut()
        .unwrap()
        .retain(|a| a["key"] != "lumen.status");
    let error = otel::import(&otlp).unwrap_err();
    assert!(error.to_string().contains("lumen.status"), "{error}");
    let empty = json!({"resourceSpans": []});
    assert!(otel::import(&empty).unwrap().is_empty());
}
