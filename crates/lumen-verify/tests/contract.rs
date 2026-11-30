use std::sync::Arc;

use lumen_core::lexical::LexicalVerifier;
use lumen_verify::contract::{EVIDENCE_FORMAT, Record};
use lumen_verify::{Checker, Limits, Request};
use serde_json::{Value, json};

const CREATED: &str = "2026-11-30T12:00:00.000Z";

fn request() -> Request {
    serde_json::from_value(json!({
        "format": lumen_verify::FORMAT,
        "id": "req-1",
        "question": "Where is the borrow checker described?",
        "answer": "The borrow checker enforces ownership rules. Lifetimes name scopes.",
        "passages": [
            {"id": "A", "text": "Intro. The borrow checker enforces ownership rules at compile time.", "source": "docs/borrow.md", "revision": "r1", "offset": 100},
            {"id": "B", "text": "Lifetimes name scopes for references.", "source": "docs/lifetimes.md"},
            "Unrelated text about cargo."
        ]
    }))
    .expect("request")
}

fn record() -> Record {
    let request = request();
    let report = Checker::new(Arc::new(LexicalVerifier), None)
        .check(&request, &Limits::default())
        .expect("check")
        .report;
    Record::new(&request, &report, CREATED)
}

fn evidence_for(record: &Record, source: &str) -> Value {
    let value = serde_json::to_value(record).unwrap();
    value["claims"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|c| c["evidence"].as_array().unwrap().clone())
        .find(|e| e["source"] == json!(source))
        .unwrap_or_else(|| panic!("no evidence from {source}"))
}

#[test]
fn record_carries_sources_and_claims() {
    let record = record();
    assert_eq!(record.format, EVIDENCE_FORMAT);
    assert_eq!(record.id, "req-1");
    assert_eq!(record.created_at, CREATED);
    let ids: Vec<&str> = record.sources.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, ["A", "B", "p3"]);
    assert_eq!(record.source("A").unwrap().offset, Some(100));
    assert_eq!(record.source("p3").unwrap().source, None);
    assert_eq!(record.claims.len(), 2);
}

#[test]
fn positions_use_source_coordinates_when_offset_is_known() {
    let record = record();
    let source = record.source("A").unwrap();
    let a = evidence_for(&record, "A");
    let quote = &a["selector"][0];
    let position = &a["selector"][1];
    assert_eq!(quote["type"], "TextQuoteSelector");
    assert_eq!(position["type"], "TextPositionSelector");
    let start = position["start"].as_u64().unwrap() as usize - 100;
    let end = position["end"].as_u64().unwrap() as usize - 100;
    let chars: Vec<char> = source.text.chars().collect();
    let exact: String = chars[start..end].iter().collect();
    assert_eq!(quote["exact"], json!(exact));
    let prefix: String = chars[..start].iter().collect();
    assert!(prefix.ends_with(quote["prefix"].as_str().unwrap()));

    let b = evidence_for(&record, "B");
    let start = b["selector"][1]["start"].as_u64().unwrap() as usize;
    let end = b["selector"][1]["end"].as_u64().unwrap() as usize;
    let text: Vec<char> = record.source("B").unwrap().text.chars().collect();
    let exact: String = text[start..end].iter().collect();
    assert_eq!(b["selector"][0]["exact"], json!(exact));
}

#[test]
fn record_round_trips_byte_for_byte() {
    let first = serde_json::to_string(&record()).unwrap();
    let back: Record = serde_json::from_str(&first).expect("read");
    assert_eq!(serde_json::to_string(&back).unwrap(), first);
}

#[test]
fn unknown_fields_and_wrong_selector_types_are_refused() {
    let mut value = serde_json::to_value(record()).unwrap();
    value["extra"] = json!(1);
    assert!(serde_json::from_value::<Record>(value).is_err());

    let mut value = serde_json::to_value(record()).unwrap();
    value["claims"][0]["evidence"][0]["selector"][0]["type"] = json!("TextPositionSelector");
    assert!(serde_json::from_value::<Record>(value).is_err());

    let mut value = serde_json::to_value(record()).unwrap();
    value["claims"][0]["evidence"][0]["selector"][1]["extra"] = json!(1);
    assert!(serde_json::from_value::<Record>(value).is_err());
}

#[test]
fn id_is_derived_when_request_has_none() {
    let mut request = request();
    request.id = None;
    let mut report = Checker::new(Arc::new(LexicalVerifier), None)
        .check(&request, &Limits::default())
        .unwrap()
        .report;
    report.id = None;
    let a = Record::new(&request, &report, CREATED);
    let b = Record::new(&request, &report, CREATED);
    assert!(a.id.starts_with("ev-"));
    assert_eq!(a.id.len(), 19);
    assert_eq!(a.id, b.id);
}
