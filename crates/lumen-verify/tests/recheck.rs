use std::path::Path;

use lumen_verify::contract::Record;
use lumen_verify::recheck::{Finding, Staleness, check, summary};
use serde_json::{Value, json};

const QUOTE: &str = "The borrow checker enforces ownership rules.";
const PREFIX: &str = "alpha beta. ";
const SUFFIX: &str = " gamma delta.";
const ORIGINAL: &str = "alpha beta. The borrow checker enforces ownership rules. gamma delta.";

fn record(sources: Value, start: usize) -> Record {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas/examples/evidence-0.1.json");
    let mut value: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let evidence: Vec<Value> = sources
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            json!({
                "source": s["id"],
                "score": 1.0,
                "selector": [
                    {"type": "TextQuoteSelector", "exact": QUOTE, "prefix": PREFIX, "suffix": SUFFIX},
                    {"type": "TextPositionSelector", "start": start, "end": start + QUOTE.len()}
                ]
            })
        })
        .collect();
    value["sources"] = sources;
    value["claims"] = json!([{
        "index": 0, "start": 0, "end": QUOTE.len(), "text": QUOTE,
        "verdict": "supported", "score": 1.0, "reasons": [], "evidence": evidence
    }]);
    serde_json::from_value(value).unwrap()
}

fn one(doc: Option<&str>) -> Finding {
    let record = record(
        json!([{"id": "A", "text": QUOTE, "source": "f.md", "offset": 0}]),
        PREFIX.len(),
    );
    let mut findings = check(&record, |_| doc);
    assert_eq!(findings.len(), 1);
    findings.remove(0)
}

#[test]
fn unchanged_text_is_intact() {
    let f = one(Some(ORIGINAL));
    assert_eq!(f.verdict, Staleness::Intact);
    assert!(!f.context_changed);
    assert_eq!((f.start, f.end, f.new_start), (12, 56, None));
}

#[test]
fn intact_flags_changed_context() {
    let f = one(Some(&ORIGINAL.replace("alpha", "ALPHA")));
    assert_eq!(f.verdict, Staleness::Intact);
    assert!(f.context_changed);
}

#[test]
fn shifted_text_is_moved() {
    let f = one(Some(&format!("A new first line.\n{ORIGINAL}")));
    assert_eq!(f.verdict, Staleness::Moved);
    assert_eq!((f.new_start, f.new_end), (Some(30), Some(74)));
    assert!(!f.repeated);
    assert!(!f.context_changed);
}

#[test]
fn moved_flags_a_repeated_quote() {
    let f = one(Some(&format!("{QUOTE} first.\n{ORIGINAL}")));
    assert_eq!(f.verdict, Staleness::Moved);
    assert!(f.repeated);
    assert_eq!(f.new_start, Some(QUOTE.len() + 8 + PREFIX.len()));
}

#[test]
fn edited_text_is_changed_with_a_proposal() {
    let f = one(Some(&ORIGINAL.replace("enforces", "checks")));
    assert_eq!(f.verdict, Staleness::Changed);
    assert_eq!(
        f.proposed.as_deref(),
        Some("The borrow checker checks ownership rules.")
    );
}

#[test]
fn rewritten_text_is_lost() {
    assert_eq!(
        one(Some("Something else entirely.")).verdict,
        Staleness::Lost
    );
}

#[test]
fn absent_file_is_missing() {
    assert_eq!(one(None).verdict, Staleness::Missing);
}

#[test]
fn passage_without_offset_is_found_by_quote() {
    let record = record(json!([{"id": "A", "text": QUOTE, "source": "f.md"}]), 0);
    let findings = check(&record, |_| Some(ORIGINAL));
    assert_eq!(findings[0].verdict, Staleness::Intact);
    assert_eq!(
        (findings[0].new_start, findings[0].new_end),
        (Some(12), Some(56))
    );
}

#[test]
fn passage_without_source_is_unanchored_and_not_stale() {
    let record = record(json!([{"id": "p1", "text": QUOTE}]), 0);
    let findings = check(&record, |_| panic!("nothing to read"));
    assert_eq!(findings[0].verdict, Staleness::Unanchored);
    let s = summary(&findings);
    assert!(s.ok);
    assert_eq!(s.verdicts["unanchored"], 1);
}

#[test]
fn summary_fails_on_any_stale_item() {
    let record = record(
        json!([
            {"id": "A", "text": QUOTE, "source": "a.md", "offset": 0},
            {"id": "B", "text": QUOTE, "source": "b.md", "offset": 0}
        ]),
        PREFIX.len(),
    );
    let findings = check(&record, |path| (path == "a.md").then_some(ORIGINAL));
    let s = summary(&findings);
    assert!(!s.ok);
    assert_eq!((s.verdicts["intact"], s.verdicts["missing"]), (1, 1));
}
