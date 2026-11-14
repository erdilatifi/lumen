#![cfg(feature = "onnx")]

use lumen_core::traits::{EmbedKind, dot};
use lumen_models::{load_embedder, load_reranker, load_verifier, models_dir};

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
