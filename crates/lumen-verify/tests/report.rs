use std::collections::{HashMap, HashSet};
use std::process::Command;
use std::sync::Arc;

use lumen_core::lexical::LexicalVerifier;
use lumen_core::traits::Verifier;
use lumen_verify::check::status;
use lumen_verify::format::SentenceReport;
use lumen_verify::request::parse;
use lumen_verify::{Checker, Limits, Reason, Report, Request, VerdictName, VerifyError};
use serde_json::{Value, json};

fn request(body: Value) -> Request {
    let mut body = body;
    if body.get("format").is_none() {
        body["format"] = json!(lumen_verify::FORMAT);
    }
    serde_json::from_value(body).unwrap()
}

fn chars(text: &str, start: usize, end: usize) -> String {
    text.chars().skip(start).take(end - start).collect()
}

fn lexical() -> Checker {
    Checker::new(Arc::new(LexicalVerifier), None)
}

fn check(body: Value) -> Result<Report, VerifyError> {
    lexical()
        .check(&request(body), &Limits::default())
        .map(|o| o.report)
}

fn kind(body: Value) -> &'static str {
    check(body).unwrap_err().kind()
}

#[test]
fn invalid_requests_name_their_problem() {
    let passage = json!(["The cache is flushed when the server stops."]);
    let invalid = "verify/invalid-request";
    let too_large = "verify/too-large";
    let cases = [
        (json!({"answer": "", "passages": passage}), invalid),
        (json!({"answer": "  \n ", "passages": passage}), invalid),
        (
            json!({"format": "lumen-verify/0.2", "answer": "A b c.", "passages": passage}),
            invalid,
        ),
        (
            json!({"answer": "A b c.", "passages": passage, "options": {"mode": "strict"}}),
            invalid,
        ),
        (
            json!({"answer": "A b c.", "passages": passage, "options": {"mode": "fast"}}),
            invalid,
        ),
        (
            json!({"answer": "A b c.", "passages": passage, "options": {"assurance": "high"}}),
            invalid,
        ),
        (
            json!({"answer": "Alpha beta.", "passages": passage, "answer_sentences": [[0, 11]], "options": {"assurance": "exact"}}),
            invalid,
        ),
        (json!({"answer": "A b c.", "passages": []}), invalid),
        (
            json!({"answer": "A b c.", "passages": [{"id": "a", "text": "x"}, {"id": "a", "text": "y"}]}),
            invalid,
        ),
        (
            json!({"answer": "A b c.", "passages": [{"id": "", "text": "x"}]}),
            invalid,
        ),
        (
            json!({"answer": "A b c.", "passages": passage, "citations": [{"sentence": 3, "passages": ["p1"]}]}),
            invalid,
        ),
        (
            json!({"answer": "A b c.", "passages": passage, "citations": [{"sentence": 0, "passages": ["nope"]}]}),
            invalid,
        ),
        (
            json!({"answer": "Alpha beta. Gamma delta.", "passages": passage, "answer_sentences": [[0, 11], [5, 24]]}),
            invalid,
        ),
        (
            json!({"answer": "Alpha beta.", "passages": passage, "answer_sentences": [[0, 99]]}),
            invalid,
        ),
        (
            json!({"answer": "Alpha beta. ...", "passages": passage, "answer_sentences": [[11, 15]]}),
            invalid,
        ),
        (
            json!({"answer": "A b c.", "passages": vec!["x"; 65]}),
            too_large,
        ),
        (
            json!({"answer": "Word here. ".repeat(201), "passages": passage}),
            too_large,
        ),
    ];
    for (body, expected) in cases {
        assert_eq!(kind(body.clone()), expected, "{body}");
    }
    let limits = Limits {
        max_bytes: 10,
        ..Limits::default()
    };
    assert_eq!(
        parse(br#"{"format":"lumen-verify/0.1"}"#, &limits)
            .unwrap_err()
            .kind(),
        too_large
    );
    assert_eq!(
        parse(
            br#"{"format":"lumen-verify/0.1","answer":"a","passages":["b"],"extra":1}"#,
            &Limits::default()
        )
        .unwrap_err()
        .kind(),
        invalid
    );
}

#[test]
fn offsets_slice_the_original_strings_by_code_point() {
    let passage = "Intro line.\r\nThe cache\u{200b} is flushed 🚀 when the server stops.\r\nLogs rotate daily.";
    let answer = "Note 🙂 first.\r\nThe cache\u{200b} is flushed 🚀 when the server stops.";
    let report = check(json!({"answer": answer, "passages": [passage]})).unwrap();
    assert_eq!(report.sentences.len(), 2);
    for sentence in &report.sentences {
        assert_eq!(chars(answer, sentence.start, sentence.end), sentence.text);
        for evidence in &sentence.evidence {
            assert_eq!(chars(passage, evidence.start, evidence.end), evidence.quote);
        }
    }
    let flushed = &report.sentences[1];
    assert_eq!(
        flushed.text,
        "The cache\u{200b} is flushed 🚀 when the server stops."
    );
    assert_eq!(flushed.verdict, VerdictName::Supported);
    assert!(flushed.evidence[0].quote.contains("flushed 🚀 when"));
}

#[test]
fn passage_offsets_shift_source_offsets() {
    let report = check(json!({
        "answer": "The cache is flushed when the server stops.",
        "passages": [{
            "id": "doc", "text": "The cache is flushed when the server stops.",
            "source": "guide.md", "revision": "r7", "offset": 100
        }]
    }))
    .unwrap();
    let evidence = &report.sentences[0].evidence[0];
    assert_eq!(evidence.source.as_deref(), Some("guide.md"));
    assert_eq!(evidence.revision.as_deref(), Some("r7"));
    assert_eq!(evidence.source_start, Some(100 + evidence.start));
    assert_eq!(evidence.source_end, Some(100 + evidence.end));
}

fn sentence(verdict: VerdictName, reasons: &[Reason]) -> SentenceReport {
    SentenceReport {
        index: 0,
        start: 0,
        end: 0,
        text: String::new(),
        verdict,
        score: 0.0,
        probability: None,
        reasons: reasons.to_vec(),
        evidence: Vec::new(),
        backend: None,
    }
}

#[test]
fn status_follows_the_first_matching_rule() {
    use Reason::{NotCheckable, UnsupportedLanguage};
    use VerdictName::{Contradicted, Partial, Supported, Uncertain, Unsupported};
    let skipped = sentence(Uncertain, &[NotCheckable]);
    let foreign = sentence(Uncertain, &[UnsupportedLanguage]);
    let cases = [
        (
            vec![sentence(Supported, &[]), sentence(Contradicted, &[])],
            Contradicted,
        ),
        (vec![skipped.clone(), foreign.clone()], Uncertain),
        (vec![sentence(Uncertain, &[Reason::LowMargin])], Uncertain),
        (vec![sentence(Supported, &[]), skipped.clone()], Supported),
        (
            vec![sentence(Unsupported, &[]), sentence(Uncertain, &[])],
            Unsupported,
        ),
        (
            vec![sentence(Supported, &[]), sentence(Uncertain, &[])],
            Partial,
        ),
        (vec![sentence(Partial, &[])], Partial),
        (
            vec![sentence(Supported, &[]), sentence(Unsupported, &[])],
            Partial,
        ),
    ];
    for (sentences, expected) in cases {
        assert_eq!(status(&sentences), expected, "{sentences:?}");
    }
}

#[test]
fn verified_text_keeps_only_supported_sentences() {
    let report = check(json!({
        "answer": "The cache is flushed when the server stops. The moon is made of cheese.",
        "passages": ["The cache is flushed when the server stops."]
    }))
    .unwrap();
    assert_eq!(
        report.verified_text,
        "The cache is flushed when the server stops."
    );
    assert_eq!(report.summary.supported, 1);
    assert_eq!(report.summary.unsupported, 1);
    assert_eq!(report.status, VerdictName::Partial);
}

struct Asymmetric;

impl Verifier for Asymmetric {
    fn id(&self) -> &str {
        "asymmetric"
    }

    fn entailment(&self, claim: &str, premises: &[String]) -> lumen_core::Result<Vec<f32>> {
        Ok(premises
            .iter()
            .map(|p| ((claim.len() * 7 + p.len() * 3) % 10) as f32 / 10.0)
            .collect())
    }
}

const ANSWER: &str = "The cache is flushed when the server stops, and logs rotate daily. \
    The pool has 4 workers. Thanks! The timeout is 60 seconds.";
const PASSAGES: [&str; 2] = [
    "The cache is flushed when the server stops. Logs rotate daily at midnight.",
    "The pool has 4 workers and each worker owns a queue. The timeout is 30 seconds.",
];

fn both_ways(verifier: Arc<dyn Verifier>) {
    let body = request(json!({"answer": ANSWER, "passages": PASSAGES}));
    let mut checker = Checker::new(verifier, None);
    let batched = checker.check(&body, &Limits::default()).unwrap();
    checker.batched = false;
    let unbatched = checker.check(&body, &Limits::default()).unwrap();
    assert_eq!(
        serde_json::to_value(&batched.report).unwrap(),
        serde_json::to_value(&unbatched.report).unwrap()
    );
    assert!(batched.pairs.batched > 0, "{:?}", batched.pairs);
    assert_eq!(batched.pairs.live, 0, "{:?}", batched.pairs);
}

#[test]
fn batched_checks_equal_unbatched_checks() {
    both_ways(Arc::new(LexicalVerifier));
    both_ways(Arc::new(Asymmetric));
}

fn package_names(metadata: &Value) -> HashMap<&str, &str> {
    metadata["packages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (p["id"].as_str().unwrap(), p["name"].as_str().unwrap()))
        .collect()
}

#[test]
fn no_network_crate_is_reachable() {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let manifest = concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml");
    let output = Command::new(cargo)
        .args([
            "metadata",
            "--format-version",
            "1",
            "--manifest-path",
            manifest,
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let metadata: Value = serde_json::from_slice(&output.stdout).unwrap();
    let names = package_names(&metadata);
    let nodes: HashMap<&str, &Value> = metadata["resolve"]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| (n["id"].as_str().unwrap(), n))
        .collect();
    let root = names
        .iter()
        .find(|(_, name)| **name == "lumen-verify")
        .map(|(id, _)| *id)
        .unwrap();
    let mut seen = HashSet::new();
    let mut stack = vec![(root, true)];
    while let Some((id, is_root)) = stack.pop() {
        if !seen.insert(id) {
            continue;
        }
        for dep in nodes[id]["deps"].as_array().unwrap() {
            let wanted = dep["dep_kinds"]
                .as_array()
                .unwrap()
                .iter()
                .any(|k| k["kind"].is_null() || (is_root && k["kind"].as_str() == Some("dev")));
            if wanted {
                stack.push((dep["pkg"].as_str().unwrap(), false));
            }
        }
    }
    let reached: HashSet<&str> = seen.iter().map(|id| names[id]).collect();
    for banned in ["reqwest", "hyper", "tokio", "ureq", "h2", "lumen-models"] {
        assert!(!reached.contains(banned), "{banned} is reachable");
    }
    assert!(reached.contains("lumen-core"));
}
