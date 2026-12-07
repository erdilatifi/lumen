use lumen_verify::Request;

const BACKEND: &str = "nli-deberta-v3-xsmall";

#[tokio::test]
#[ignore = "needs the nli-deberta-v3-xsmall weights"]
async fn a_pair_scores_the_same_alone_and_beside_others() {
    let root = lumen_models::models_dir();
    let (verifier, _) = lumen_models::open_verifier(BACKEND, &root).await.unwrap();
    let input = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../benchmarks/verify-baseline/five.jsonl"
    ))
    .unwrap();
    let request: Request = serde_json::from_str(input.lines().next().unwrap()).unwrap();
    let premises: Vec<String> = serde_json::to_value(&request).unwrap()["passages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["text"].as_str().or(p.as_str()).unwrap().to_string())
        .collect();
    assert!(premises.len() > 1);
    let together = verifier.entailment(&request.answer, &premises).unwrap();
    for (premise, score) in premises.iter().zip(together) {
        let alone = verifier
            .entailment(&request.answer, std::slice::from_ref(premise))
            .unwrap();
        assert_eq!(alone, vec![score], "{premise}");
    }
}
