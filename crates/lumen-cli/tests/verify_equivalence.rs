use std::collections::HashMap;

use lumen_verify::{Checker, Limits, Request, SentenceReport};
use serde_json::json;

const BACKEND: &str = "nli-deberta-v3-xsmall";

#[tokio::test]
#[ignore = "needs the nli-deberta-v3-xsmall weights"]
async fn scores_do_not_depend_on_composition_or_order() {
    let root = lumen_models::models_dir();
    let (verifier, sha256) = lumen_models::open_verifier(BACKEND, &root).await.unwrap();
    let input = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../benchmarks/verify-baseline/five.jsonl"
    ))
    .unwrap();
    let request: Request = serde_json::from_str(input.lines().next().unwrap()).unwrap();
    let body = serde_json::to_value(&request).unwrap();
    let mut premises: Vec<String> = body["passages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["text"].as_str().or(p.as_str()).unwrap().to_string())
        .collect();
    assert!(premises.len() > 1);
    let alone: HashMap<String, f32> = premises
        .iter()
        .map(|p| {
            let score = verifier.entailment(&request.answer, std::slice::from_ref(p));
            (p.clone(), score.unwrap()[0])
        })
        .collect();
    for _ in 0..2 {
        let together = verifier.entailment(&request.answer, &premises).unwrap();
        for (premise, score) in premises.iter().zip(together) {
            assert_eq!(score, alone[premise], "{premise}");
        }
        premises.reverse();
    }

    let checker = Checker::new(verifier, sha256);
    let check = |answer: &str| -> Vec<SentenceReport> {
        let mut changed = body.clone();
        changed["answer"] = json!(answer);
        let request: Request = serde_json::from_value(changed).unwrap();
        checker
            .check(&request, &Limits::default())
            .unwrap()
            .report
            .sentences
    };
    let sentences: Vec<String> = check(&request.answer)
        .iter()
        .map(|s| s.text.clone())
        .collect();
    assert!(sentences.len() > 1);
    let results = |reports: Vec<SentenceReport>| -> Vec<_> {
        reports
            .into_iter()
            .map(|s| (s.text, s.verdict, s.score))
            .collect()
    };
    let mut expected = results(sentences.iter().flat_map(|s| check(s)).collect());
    assert_eq!(results(check(&sentences.join(" "))), expected);
    expected.reverse();
    let reversed: Vec<&str> = sentences.iter().rev().map(String::as_str).collect();
    assert_eq!(results(check(&reversed.join(" "))), expected);
}
