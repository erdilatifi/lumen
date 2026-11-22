use lumen_verify::{Checker, Limits, Request};

const BACKEND: &str = "nli-deberta-v3-xsmall";
const MAX_FLIP_SHARE: f64 = 0.02;

#[tokio::test]
#[ignore = "needs the nli-deberta-v3-xsmall weights"]
async fn batched_verdicts_match_unbatched_on_dev_claims() {
    let root = lumen_models::models_dir();
    let (verifier, sha256) = lumen_models::open_verifier(BACKEND, &root).await.unwrap();
    let input = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../benchmarks/verify-baseline/single.jsonl"
    ))
    .unwrap();
    let requests: Vec<Request> = input
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let mut checker = Checker::new(verifier, sha256);
    let limits = Limits::default();
    let verdicts = |checker: &Checker| -> Vec<_> {
        requests
            .iter()
            .flat_map(|r| checker.check(r, &limits).unwrap().report.sentences)
            .map(|s| s.verdict)
            .collect()
    };
    let batched = verdicts(&checker);
    checker.batched = false;
    let unbatched = verdicts(&checker);
    let flips = batched
        .iter()
        .zip(&unbatched)
        .filter(|(a, b)| a != b)
        .count();
    let share = flips as f64 / batched.len() as f64;
    println!(
        "{BACKEND}: {flips} of {} sentences change verdict between batched and unbatched checks ({:.1}%)",
        batched.len(),
        share * 100.0
    );
    assert!(share <= MAX_FLIP_SHARE, "flip share {share}");
}
