use std::sync::Arc;

use lumen_core::events::Contradiction;
use lumen_core::lexical::LexicalVerifier;
use lumen_core::traits::Verifier;
use lumen_verify::typed::{ALL, SHIPPED};
use lumen_verify::{Checker, Limits, Reason, Report, Request, VerdictName};
use serde_json::{Value, json};

struct Fixed(f32);

impl Verifier for Fixed {
    fn id(&self) -> &str {
        "fixed"
    }

    fn entailment(&self, _claim: &str, premises: &[String]) -> lumen_core::Result<Vec<f32>> {
        Ok(vec![self.0; premises.len()])
    }
}

fn request(body: Value) -> Request {
    let mut body = body;
    body["format"] = json!(lumen_verify::FORMAT);
    serde_json::from_value(body).unwrap()
}

fn run(checker: &Checker, body: Value) -> Report {
    checker
        .check(&request(body), &Limits::default())
        .unwrap()
        .report
}

fn lexical(answer: &str, passage: &str) -> Report {
    let checker = Checker::new(Arc::new(LexicalVerifier), None);
    run(&checker, json!({ "answer": answer, "passages": [passage] }))
}

fn only(report: &Report) -> (VerdictName, Vec<Reason>) {
    let [sentence] = report.sentences.as_slice() else {
        panic!("expected one sentence, got {:?}", report.sentences);
    };
    (sentence.verdict, sentence.reasons.clone())
}

#[test]
fn a_supported_score_inside_the_margin_is_uncertain() {
    let mut checker = Checker::new(Arc::new(Fixed(0.52)), None);
    checker.margin = 0.1;
    let report = run(
        &checker,
        json!({
            "answer": "The cache keeps its entries on the local disk.",
            "passages": ["Entries are written to disk by the cache layer."]
        }),
    );
    assert_eq!(
        only(&report),
        (VerdictName::Uncertain, vec![Reason::LowMargin])
    );
}

#[test]
fn reasons_name_what_went_wrong() {
    let digit = lexical("The timeout is 60 seconds.", "The timeout is 30 seconds.");
    assert_eq!(
        only(&digit),
        (VerdictName::Contradicted, vec![Reason::NumberMismatch])
    );
    let word = lexical(
        "The pool starts five worker threads.",
        "The pool starts four worker threads.",
    );
    assert!(only(&word).1.contains(&Reason::NumberMismatch));
    let name = lexical(
        "The scheduler sends jobs from queue 8 to Rayon for execution.",
        "The scheduler sends jobs from queue-8 to Tokio for execution.",
    );
    let (verdict, reasons) = only(&name);
    assert_eq!(verdict, VerdictName::Contradicted);
    assert!(reasons.contains(&Reason::EntityMismatch), "{reasons:?}");
    assert!(!reasons.contains(&Reason::NumberMismatch), "{reasons:?}");
    let negation = lexical(
        "The cache is not flushed when the server stops.",
        "The cache is flushed when the server stops.",
    );
    assert_eq!(
        only(&negation),
        (VerdictName::Contradicted, vec![Reason::NegationMismatch])
    );
    let unrelated = lexical(
        "The garbage collector frees memory every night.",
        "Lifetimes ensure that references stay valid.",
    );
    assert_eq!(
        only(&unrelated),
        (VerdictName::Unsupported, vec![Reason::NoEntailingPassage])
    );
    let thanks = lexical("Thanks!", "Lifetimes ensure that references stay valid.");
    assert_eq!(
        only(&thanks),
        (VerdictName::Uncertain, vec![Reason::NotCheckable])
    );
    let number = lexical("It is 42.", "The answer is 42.");
    assert!(!only(&number).1.contains(&Reason::NotCheckable));
    assert_ne!(only(&number).0, VerdictName::Uncertain);
}

#[test]
fn inline_tags_never_select_passages() {
    let checker = Checker::new(Arc::new(LexicalVerifier), None);
    let report = run(
        &checker,
        json!({
            "answer": "The cache is flushed when the server stops. [S1]",
            "passages": [{
                "id": "doc-a",
                "text": "Caching is optional. The cache is flushed when the server stops. Logs rotate daily."
            }]
        }),
    );
    let sentence = &report.sentences[0];
    assert_eq!(sentence.verdict, VerdictName::Supported);
    let evidence = &sentence.evidence[0];
    assert_eq!(evidence.passage, "doc-a");
    assert_eq!(
        evidence.quote.trim_end_matches('.'),
        "The cache is flushed when the server stops"
    );
}

const PASSAGE: &str = "The cache is flushed to disk when the server stops.";

fn foreign(answer: &str, language: Option<&str>) -> Report {
    let checker = Checker::new(Arc::new(LexicalVerifier), None);
    let mut body = json!({ "answer": answer, "passages": [PASSAGE] });
    if let Some(tag) = language {
        body["options"] = json!({ "language": tag });
    }
    run(&checker, body)
}

fn all_unsupported_language(report: &Report) -> bool {
    report
        .sentences
        .iter()
        .all(|s| s.verdict == VerdictName::Uncertain && s.reasons == [Reason::UnsupportedLanguage])
}

#[test]
fn answers_not_in_english_are_uncertain() {
    let german = "Der Cache wird geleert, wenn der Server stoppt, und die Daten werden auf der Festplatte gespeichert.";
    assert!(all_unsupported_language(&foreign(german, Some("de"))));
    for answer in [
        german,
        "サーバーが停止すると、キャッシュはディスクに書き込まれ、すべてのデータが保存されます。",
        "El servidor guarda los datos en el disco y la caché se vacía cuando el proceso termina por completo.",
        "Le serveur enregistre les données sur le disque et le cache est vidé quand le processus se termine.",
    ] {
        let report = foreign(answer, None);
        assert!(all_unsupported_language(&report), "{answer}");
        assert_eq!(report.status, VerdictName::Uncertain, "{answer}");
    }
    let english = foreign(
        "The cache is flushed to disk when the server stops, and all entries are written before the process exits.",
        None,
    );
    assert!(
        english
            .sentences
            .iter()
            .all(|s| !s.reasons.contains(&Reason::UnsupportedLanguage))
    );
    assert!(!all_unsupported_language(&foreign(PASSAGE, Some("en-GB"))));
}

fn fixed(typed: &[Contradiction], answer: &str, passages: &[&str]) -> lumen_verify::Outcome {
    let mut checker = Checker::new(Arc::new(Fixed(0.95)), None);
    checker.typed = typed.to_vec();
    let body = json!({ "answer": answer, "passages": passages });
    checker.check(&request(body), &Limits::default()).unwrap()
}

#[test]
fn typed_guards_overrule_an_entailing_score() {
    let answer = "The upload limit is 512 MB.";
    let small = "Uploads are rejected once the upload limit is 512 KB.";
    let on = fixed(&ALL, answer, &[small]);
    assert_eq!(
        only(&on.report),
        (VerdictName::Contradicted, vec![Reason::UnitMismatch])
    );
    let off = fixed(&[], answer, &[small]);
    assert_eq!(only(&off.report).0, VerdictName::Partial);
}

#[test]
fn only_the_kinds_that_passed_their_check_set_ship_on() {
    assert_eq!(SHIPPED, [Contradiction::Number, Contradiction::Unit]);
    let unit = "Uploads are rejected once the upload limit is 512 KB.";
    let shipped = Checker::new(Arc::new(Fixed(0.95)), None).typed;
    let default = fixed(&shipped, "The upload limit is 512 MB.", &[unit]);
    assert_eq!(
        only(&default.report),
        (VerdictName::Contradicted, vec![Reason::UnitMismatch])
    );
    let count = fixed(
        &shipped,
        "The library exposes 35 public functions.",
        &["The library exposes 38 public functions."],
    );
    assert_eq!(
        only(&count.report),
        (VerdictName::Contradicted, vec![Reason::NumberMismatch])
    );
}

#[test]
fn typed_guards_hold_when_any_passage_matches() {
    let answer = "The upload limit is 512 MB.";
    let both = fixed(
        &ALL,
        answer,
        &[
            "Uploads are rejected once the upload limit is 512 KB.",
            "The upload limit is 512 MB for signed-in users.",
        ],
    );
    assert_eq!(only(&both.report).0, VerdictName::Supported);
    let date = fixed(
        &ALL,
        "The outage began on 2020-01-05.",
        &["The outage began on 5 January 2020."],
    );
    assert_eq!(only(&date.report).0, VerdictName::Supported);
}

#[test]
fn quoted_sentences_skip_the_typed_guards() {
    let quoted = fixed(
        &ALL,
        "The upload limit is 512 MB.",
        &["The upload limit is 512 MB. Uploads are rejected once the upload limit is 512 KB."],
    );
    assert_eq!(only(&quoted.report).0, VerdictName::Supported);
}

struct Unscored(Option<f32>);

impl Verifier for Unscored {
    fn id(&self) -> &str {
        "unscored"
    }

    fn entailment(&self, _claim: &str, premises: &[String]) -> lumen_core::Result<Vec<f32>> {
        match self.0 {
            Some(score) => Ok(vec![score; premises.len()]),
            None => Err(lumen_core::Error::Model("out of memory".into())),
        }
    }
}

#[test]
fn a_checker_that_fails_gives_no_report() {
    for score in [None, Some(f32::NAN), Some(f32::INFINITY)] {
        let checker = Checker::new(Arc::new(Unscored(score)), None);
        let failed = checker.check(
            &request(json!({
                "answer": "The cache keeps its entries on the local disk.",
                "passages": ["Entries are written to disk by the cache layer."]
            })),
            &Limits::default(),
        );
        let Err(error) = failed else {
            panic!("a report came back for {score:?}");
        };
        assert_eq!(error.kind(), "verify/backend-failed");
        assert_eq!(error.status(), 503);
    }
}
