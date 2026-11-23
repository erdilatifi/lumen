use std::sync::LazyLock;

use std::sync::Arc;

use lumen_core::lexical::LexicalVerifier;
use lumen_verify::check::check_exact;
use lumen_verify::exact::{self, PassageForm};
use lumen_verify::{Checker, Limits, Reason, Request, VerdictName, VerifyError};
use serde_json::{Value, json};

static CASES: LazyLock<Value> = LazyLock::new(|| {
    serde_json::from_str(include_str!("fixtures/exact-cases.json")).expect("fixture")
});

fn section(name: &str) -> &'static Vec<Value> {
    CASES[name].as_array().expect("section")
}

fn text(value: &Value) -> &str {
    value.as_str().expect("string")
}

fn passage_text(value: &Value) -> &str {
    value.as_str().unwrap_or_else(|| text(&value["text"]))
}

fn numbers(value: &Value) -> Vec<Vec<usize>> {
    serde_json::from_value(value.clone()).expect("numbers")
}

fn standard(body: &Value) -> lumen_verify::Report {
    let mut body = body.clone();
    body["format"] = json!(lumen_verify::FORMAT);
    let request: Request = serde_json::from_value(body).expect("request");
    Checker::new(Arc::new(LexicalVerifier), None)
        .check(&request, &Limits::default())
        .expect("standard")
        .report
}

fn report(body: Value) -> Result<lumen_verify::Report, VerifyError> {
    let mut body = body;
    body["format"] = json!(lumen_verify::FORMAT);
    body["options"]["assurance"] = json!("exact");
    let request: Request = serde_json::from_value(body).expect("request");
    check_exact(&request, &Limits::default())
}

fn cited(case: &Value, index: usize, count: usize) -> Vec<usize> {
    let ids: Vec<String> = case["passages"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
        .map(|(i, p)| p["id"].as_str().map_or(format!("p{}", i + 1), String::from))
        .collect();
    let mut named: Vec<usize> = case["citations"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| c["sentence"] == json!(index))
        .flat_map(|c| c["passages"].as_array().unwrap().iter())
        .filter_map(|id| ids.iter().position(|known| known == text(id)))
        .collect();
    named.sort_unstable();
    named.dedup();
    if named.is_empty() {
        (0..count).collect()
    } else {
        named
    }
}

#[test]
fn canonical_matches_the_shared_fixture() {
    for case in section("canonical") {
        let form = exact::canonical(text(&case["input"]));
        assert_eq!(form.string(), text(&case["text"]));
        let origin: Vec<usize> = serde_json::from_value(case["origin"].clone()).unwrap();
        assert_eq!(form.origin, origin, "{}", case["input"]);
    }
}

#[test]
fn find_all_matches_the_shared_fixture() {
    for case in section("find") {
        let forms: Vec<PassageForm> = case["passages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| PassageForm::new(text(p)))
            .collect();
        let allowed: Vec<usize> = (0..forms.len()).collect();
        let found: Vec<Vec<usize>> = exact::find_all(text(&case["sentence"]), &forms, &allowed)
            .iter()
            .map(|o| vec![o.passage, o.start, o.end])
            .collect();
        assert_eq!(found, numbers(&case["occurrences"]), "{}", case["sentence"]);
    }
}

#[test]
fn answer_sentences_match_the_shared_fixture() {
    for case in section("answer_sentences") {
        let spans: Vec<Vec<usize>> = exact::sentences(text(&case["answer"]))
            .into_iter()
            .map(|(s, e)| vec![s, e])
            .collect();
        assert_eq!(spans, numbers(&case["spans"]), "{}", case["answer"]);
    }
}

#[test]
fn passage_sentences_match_the_shared_fixture() {
    for case in section("passage_sentences") {
        let chars: Vec<char> = text(&case["text"]).chars().collect();
        let found: Vec<Vec<usize>> = exact::passage_sentences(&chars)
            .into_iter()
            .map(|s| vec![s.start, s.end, s.paragraph])
            .collect();
        assert_eq!(found, numbers(&case["sentences"]), "{}", case["text"]);
    }
}

#[test]
fn abbreviations_hold_a_sentence_together() {
    for word in section("abbreviations") {
        let chars: Vec<char> = format!("Use {}. Then", text(word)).chars().collect();
        let dot = 4 + text(word).chars().count();
        assert!(
            exact::abbreviated(&chars, dot, dot + 1, exact::is_whitespace),
            "{word}"
        );
    }
}

#[test]
fn decide_matches_the_python_reference() {
    for case in section("decide") {
        let answer = text(&case["answer"]);
        let chars: Vec<char> = answer.chars().collect();
        let held: Vec<String> = exact::sentences(answer)
            .into_iter()
            .map(|(s, e)| chars[s..e].iter().collect())
            .collect();
        let held: Vec<&str> = held.iter().map(String::as_str).collect();
        let forms: Vec<PassageForm> = case["passages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| PassageForm::new(passage_text(p)))
            .collect();
        let question = case["question"].as_str().unwrap_or("");
        let known = exact::known(question, answer);
        let expected = case["decisions"].as_array().unwrap();
        assert_eq!(held.len(), expected.len(), "{answer}");
        for (index, want) in expected.iter().enumerate() {
            let allowed = cited(case, index, forms.len());
            let decision = exact::decide(&held, index, &forms, &allowed, &known);
            let reasons: Vec<Reason> = serde_json::from_value(want["reasons"].clone()).unwrap();
            let evidence: Vec<Vec<usize>> = decision
                .occurrences
                .iter()
                .map(|o| vec![o.passage, o.start, o.end])
                .collect();
            assert_eq!(decision.reasons, reasons, "{answer} [{index}]");
            assert_eq!(evidence, numbers(&want["evidence"]), "{answer} [{index}]");
        }
    }
}

#[test]
fn a_verbatim_sentence_is_released_with_its_span() {
    let passage = "Intro. The cache is flushed when the server stops. Done.";
    let report = report(json!({
        "answer": "The cache is flushed when the server stops.",
        "passages": [{"id": "doc", "text": passage, "offset": 10}],
    }))
    .unwrap();
    let sentence = &report.sentences[0];
    assert_eq!(sentence.verdict, VerdictName::Supported);
    assert_eq!(sentence.score, 1.0);
    assert!(sentence.reasons.is_empty());
    let evidence = &sentence.evidence[0];
    assert_eq!((evidence.start, evidence.end), (7, 49));
    assert_eq!(evidence.quote, "The cache is flushed when the server stops");
    assert_eq!(
        (evidence.source_start, evidence.source_end),
        (Some(17), Some(59))
    );
    assert_eq!(evidence.score, 1.0);
    assert_eq!(report.status, VerdictName::Supported);
    assert_eq!(
        report.verified_text,
        "The cache is flushed when the server stops."
    );
}

#[test]
fn a_paraphrase_is_held_as_not_verbatim() {
    let report = report(json!({
        "answer": "When the server stops, the cache gets flushed.",
        "passages": ["The cache is flushed when the server stops."],
    }))
    .unwrap();
    let sentence = &report.sentences[0];
    assert_eq!(sentence.verdict, VerdictName::Uncertain);
    assert_eq!(sentence.score, 0.0);
    assert_eq!(sentence.reasons, vec![Reason::NotVerbatim]);
    assert!(sentence.evidence.is_empty());
    assert_eq!(report.verified_text, "");
}

#[test]
fn a_verbatim_sentence_in_a_bad_context_is_held_with_its_evidence() {
    let report = report(json!({
        "answer": "The cache is flushed when the server stops.",
        "passages": ["It is false that the cache is flushed when the server stops."],
    }))
    .unwrap();
    let sentence = &report.sentences[0];
    assert_eq!(sentence.verdict, VerdictName::Uncertain);
    assert_eq!(sentence.score, 1.0);
    assert!(sentence.reasons.contains(&Reason::ContextPartial));
    assert_eq!(sentence.evidence.len(), 1);
}

#[test]
fn citations_limit_where_exact_looks() {
    let body = |cited: &str| {
        json!({
            "answer": "The cache is flushed when the server stops.",
            "passages": [
                {"id": "a", "text": "The cache is flushed when the server stops."},
                {"id": "b", "text": "Nothing related."},
            ],
            "citations": [{"sentence": 0, "passages": [cited]}],
        })
    };
    assert_eq!(
        report(body("a")).unwrap().sentences[0].verdict,
        VerdictName::Supported
    );
    assert_eq!(
        report(body("b")).unwrap().sentences[0].reasons,
        vec![Reason::NotVerbatim]
    );
}

#[test]
fn skipped_sentences_keep_their_reason() {
    let report = report(json!({
        "answer": "Thanks! The cache is flushed when the server stops.",
        "passages": ["The cache is flushed when the server stops."],
    }))
    .unwrap();
    assert_eq!(report.sentences[0].reasons, vec![Reason::NotCheckable]);
    assert_eq!(report.sentences[1].verdict, VerdictName::Supported);
    assert_eq!(report.status, VerdictName::Supported);
}

#[test]
fn the_report_names_the_exact_backend() {
    let report = report(json!({
        "answer": "The cache is flushed when the server stops.",
        "passages": ["The cache is flushed when the server stops."],
    }))
    .unwrap();
    assert_eq!(report.verifier.backend, "exact");
    assert_eq!(report.verifier.backend_sha256, None);
    assert_eq!(report.verifier.uncertain_margin, 0.0);
    assert_eq!(report.verifier.assurance.as_deref(), Some("exact"));
    let json = serde_json::to_value(&report).unwrap();
    assert_eq!(json["verifier"]["assurance"], "exact");
}

#[test]
fn exact_refuses_given_sentence_spans() {
    let error = report(json!({
        "answer": "The cache is flushed.",
        "passages": ["The cache is flushed."],
        "answer_sentences": [[0, 21]],
    }))
    .unwrap_err();
    assert_eq!(error.kind(), "verify/invalid-request");
}

#[test]
fn the_cue_file_parses() {
    let report = report(json!({
        "answer": "The cache is flushed when the server stops.",
        "passages": ["The cache is flushed when the server stops. That was replaced later."],
    }))
    .unwrap();
    assert!(report.sentences[0].reasons.contains(&Reason::ContextScope));
}

#[test]
fn exact_holds_an_attributed_quote_that_standard_releases() {
    let body = json!({
        "answer": "The limit is 5.",
        "passages": [{"id": "a", "text": "Critics say: The limit is 5."}],
        "citations": [{"sentence": 0, "passages": ["a"]}],
    });
    assert_eq!(standard(&body).sentences[0].verdict, VerdictName::Supported);
    let held = &report(body).unwrap().sentences[0];
    assert_eq!(held.verdict, VerdictName::Uncertain);
    assert!(
        held.reasons.contains(&Reason::ContextPartial),
        "{:?}",
        held.reasons
    );
}

#[test]
fn a_quote_cut_inside_a_number_is_not_verbatim() {
    let body = json!({
        "answer": "The limit is 5.",
        "passages": ["The limit is 5.5 today."],
    });
    let held = &report(body).unwrap().sentences[0];
    assert_eq!(held.verdict, VerdictName::Uncertain);
    assert_eq!(held.reasons, vec![Reason::NotVerbatim]);
    let forms = [PassageForm::new("The limit is 5.5 today.")];
    assert!(exact::find_all("The limit is 5", &forms, &[0]).is_empty());
}

#[test]
fn typographic_quotes_and_dashes_match_their_ascii_forms() {
    let passage = "The pack holds \u{201c}twelve cells\u{201d} in total \u{2013} always.";
    let report = report(json!({
        "answer": "The pack holds \"twelve cells\" in total - always.",
        "passages": [passage],
    }))
    .unwrap();
    let sentence = &report.sentences[0];
    assert_eq!(
        sentence.verdict,
        VerdictName::Supported,
        "{:?}",
        sentence.reasons
    );
    let evidence = &sentence.evidence[0];
    let slice: String = passage
        .chars()
        .skip(evidence.start)
        .take(evidence.end - evidence.start)
        .collect();
    assert_eq!(evidence.quote, slice);
    assert!(slice.contains('\u{2013}'));
}

#[test]
fn a_standard_report_has_no_assurance() {
    let body = json!({
        "answer": "The cache is flushed when the server stops.",
        "passages": ["The cache is flushed when the server stops."],
    });
    let json = serde_json::to_value(standard(&body)).unwrap();
    assert!(json["verifier"].get("assurance").is_none());
}
