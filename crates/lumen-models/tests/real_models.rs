#![cfg(feature = "onnx")]

use lumen_core::traits::{EmbedKind, dot};
use lumen_models::{
    DEFAULT_READER, load_embedder, load_reader, load_reranker, load_verifier, models_dir, pull,
};

#[tokio::test]
#[ignore = "downloads models from Hugging Face"]
async fn bge_small_ranks_relevant_passage_first() {
    let e = load_embedder("bge-small-en-v1.5", &models_dir())
        .await
        .unwrap();
    let q = e
        .embed(
            &["How do I borrow a value mutably?".into()],
            EmbedKind::Query,
        )
        .unwrap();
    let p = e
        .embed(
            &[
                "A mutable reference lets you change a borrowed value: use &mut.".into(),
                "Tokio is an asynchronous runtime for the Rust language.".into(),
            ],
            EmbedKind::Passage,
        )
        .unwrap();
    assert_eq!(q[0].len(), 384);
    assert!(dot(&q[0], &p[0]) > dot(&q[0], &p[1]));
}

#[tokio::test]
#[ignore = "downloads models from Hugging Face"]
async fn reranker_and_nli_agree_with_obvious_cases() {
    let r = load_reranker("ms-marco-minilm-l6", &models_dir())
        .await
        .unwrap();
    let s = r
        .score(
            "what is ownership",
            &[
                "Ownership is a set of rules that govern memory.".into(),
                "Bananas are yellow.".into(),
            ],
        )
        .unwrap();
    assert!(s[0] > s[1]);
    let v = load_verifier("nli-deberta-v3-xsmall", &models_dir())
        .await
        .unwrap();
    let e = v
        .entailment(
            "Each value in Rust has an owner.",
            &[
                "Each value in Rust has an owner, and there can only be one owner at a time."
                    .into(),
                "Bananas are yellow.".into(),
            ],
        )
        .unwrap();
    assert!(e[0] > 0.7, "entailment {e:?}");
    assert!(e[1] < 0.3, "entailment {e:?}");
}

#[tokio::test]
#[ignore = "downloads models from Hugging Face"]
async fn reader_finds_the_answer_span_and_abstains_on_unrelated_text() {
    pull(DEFAULT_READER, &models_dir()).await.unwrap();
    let r = load_reader(DEFAULT_READER, &models_dir()).unwrap().unwrap();
    let passages = [
        "The default request timeout is 30 seconds, after which the client gives up.".to_string(),
        "Bananas are yellow and grow in bunches.".to_string(),
    ];
    let spans = r
        .read("What is the default request timeout?", &passages)
        .unwrap();
    let hit = spans[0].unwrap();
    assert!(passages[0][hit.start..hit.end].contains("30 seconds"));
    assert!(spans[1].is_none_or(|s| s.margin < hit.margin));
}
