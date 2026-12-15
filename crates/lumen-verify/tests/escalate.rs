use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use lumen_core::traits::Verifier;
use lumen_verify::{Checker, Escalation, Lazy, LazyVerifier, Limits, Request, VerifyError};
use serde_json::{Value, json};

struct Fixed(&'static str, f32);

impl Verifier for Fixed {
    fn id(&self) -> &str {
        self.0
    }

    fn entailment(&self, _claim: &str, premises: &[String]) -> lumen_core::Result<Vec<f32>> {
        Ok(vec![self.1; premises.len()])
    }
}

struct Counting {
    loads: AtomicUsize,
    fails: bool,
}

impl LazyVerifier for Counting {
    fn id(&self) -> &str {
        "large"
    }

    fn get(&self) -> Result<(Arc<dyn Verifier>, Option<String>), VerifyError> {
        self.loads.fetch_add(1, Ordering::SeqCst);
        if self.fails {
            return Err(VerifyError::Unavailable("large is not installed".into()));
        }
        Ok((Arc::new(Fixed("large", 0.99)), Some("abc".into())))
    }
}

fn cascade(small: f32, fails: bool) -> (Checker, Arc<Counting>) {
    let lazy = Arc::new(Counting {
        loads: AtomicUsize::new(0),
        fails,
    });
    let checker = Checker {
        escalation: Some(Escalation {
            verifier: lazy.clone(),
            low: 0.3,
            high: 0.9,
        }),
        ..Checker::new(Arc::new(Fixed("small", small)), None)
    };
    (checker, lazy)
}

fn request(assurance: &str) -> Request {
    let body: Value = json!({
        "format": lumen_verify::FORMAT,
        "answer": "The cache keeps its entries on the local disk.",
        "passages": ["Entries are written to disk by the cache layer."],
        "options": { "assurance": assurance }
    });
    serde_json::from_value(body).unwrap()
}

fn refused(checker: &Checker, request: Request) -> VerifyError {
    match checker.check(&request, &Limits::default()) {
        Err(e) => e,
        Ok(_) => panic!("expected a refusal"),
    }
}

#[test]
fn in_band_sentences_are_rejudged_by_the_large_backend() {
    let (checker, lazy) = cascade(0.5, false);
    let report = checker
        .check(&request("high"), &Limits::default())
        .unwrap()
        .report;
    let info = report.verifier.escalation.as_ref().unwrap();
    assert_eq!((info.escalated, info.low, info.high), (1, 0.3, 0.9));
    assert_eq!(info.backend_sha256.as_deref(), Some("abc"));
    assert_eq!(report.verifier.assurance.as_deref(), Some("high"));
    let [sentence] = report.sentences.as_slice() else {
        panic!("expected one sentence");
    };
    assert_eq!(sentence.backend.as_deref(), Some("large"));
    assert!((sentence.score - 0.99).abs() < 1e-6);
    assert_eq!(lazy.loads.load(Ordering::SeqCst), 1);
}

#[test]
fn out_of_band_sentences_never_load_the_large_backend() {
    for score in [0.95, 0.1, 0.9] {
        let (checker, lazy) = cascade(score, true);
        let report = checker
            .check(&request("high"), &Limits::default())
            .unwrap()
            .report;
        let info = report.verifier.escalation.as_ref().unwrap();
        assert_eq!(info.escalated, 0);
        assert_eq!(info.backend_sha256, None);
        assert_eq!(report.sentences[0].backend.as_deref(), Some("small"));
        assert!((report.sentences[0].score - f64::from(score)).abs() < 1e-4);
        assert_eq!(lazy.loads.load(Ordering::SeqCst), 0);
    }
}

#[test]
fn standard_requests_ignore_the_cascade() {
    let (checker, lazy) = cascade(0.5, true);
    let report = checker
        .check(&request("standard"), &Limits::default())
        .unwrap()
        .report;
    assert!(report.verifier.escalation.is_none());
    assert!(report.verifier.assurance.is_none());
    assert!(report.sentences[0].backend.is_none());
    assert_eq!(lazy.loads.load(Ordering::SeqCst), 0);
}

#[test]
fn high_without_a_cascade_is_invalid() {
    let checker = Checker::new(Arc::new(Fixed("small", 0.5)), None);
    let err = refused(&checker, request("high"));
    assert!(matches!(err, VerifyError::Invalid(m) if m.contains("needs a cascade")));
}

#[test]
fn a_failed_load_is_an_error_not_a_silent_fallback() {
    let (checker, _) = cascade(0.5, true);
    let err = refused(&checker, request("high"));
    assert!(matches!(err, VerifyError::Unavailable(_)));
}

#[test]
fn unknown_assurance_lists_high() {
    let (checker, _) = cascade(0.5, false);
    let err = refused(&checker, request("max"));
    assert!(matches!(err, VerifyError::Invalid(m) if m.contains("\"high\"")));
}

#[test]
fn lazy_loads_once_and_keeps_the_outcome() {
    let calls = Arc::new(AtomicUsize::new(0));
    let seen = calls.clone();
    let lazy = Lazy::new("large", move || {
        seen.fetch_add(1, Ordering::SeqCst);
        Err(VerifyError::DoesNotFit("large needs 1076 MB".into()))
    });
    assert_eq!(lazy.id(), "large");
    assert!(lazy.get().is_err());
    assert!(matches!(lazy.get(), Err(VerifyError::DoesNotFit(_))));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[test]
fn an_escalated_sentence_keeps_the_first_tier_verdict_and_score() {
    let (checker, _) = cascade(0.5, false);
    let outcome = checker.check(&request("high"), &Limits::default()).unwrap();
    let [tiers] = outcome.escalated.as_slice() else {
        panic!("expected one escalated sentence");
    };
    let sentence = &outcome.report.sentences[0];
    assert_eq!(tiers.sentence, sentence.index);
    assert!((tiers.fast.score - 0.5).abs() < 1e-4);
    assert_eq!(tiers.accurate.verdict, sentence.verdict);
    assert_eq!(tiers.accurate.score, sentence.score);
    assert_ne!(tiers.fast.verdict, tiers.accurate.verdict);
    let (standard, _) = cascade(0.5, true);
    let outcome = standard
        .check(&request("standard"), &Limits::default())
        .unwrap();
    assert!(outcome.escalated.is_empty());
}
