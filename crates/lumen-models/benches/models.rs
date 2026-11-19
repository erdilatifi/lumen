use std::hint::black_box;
use std::slice;

use criterion::{Criterion, criterion_group, criterion_main};
use lumen_core::traits::{EmbedKind, Embedder};
use lumen_models::{HashEmbedder, load_embedder, load_reranker, load_verifier, models_dir};

const EMBEDDER: &str = "bge-small-en-v1.5";
const RERANKER: &str = "ms-marco-minilm-l6";
const VERIFIER: &str = "nli-deberta-v3-xsmall";

fn present(id: &str) -> bool {
    models_dir().join(id).join("model.onnx").exists()
}

fn passages() -> Vec<String> {
    (0..10)
        .map(|i| {
            format!(
                "Passage {i}: moving a value hands ownership to the callee, while borrowing lends a reference and keeps ownership with the caller."
            )
        })
        .collect()
}

fn models(c: &mut Criterion) {
    let runtime = tokio::runtime::Runtime::new().expect("tokio runtime");
    let root = models_dir();
    let query = "how does borrowing differ from moving".to_string();
    let docs = passages();
    let mut group = c.benchmark_group("models");
    group.sample_size(20);

    let hash = HashEmbedder::new(384);
    group.bench_function("embed/hash-384 query", |b| {
        b.iter(|| hash.embed(black_box(slice::from_ref(&query)), EmbedKind::Query))
    });
    if present(EMBEDDER) {
        let model = runtime
            .block_on(load_embedder(EMBEDDER, &root))
            .expect("embedder");
        group.bench_function(format!("embed/{EMBEDDER} query"), |b| {
            b.iter(|| model.embed(black_box(slice::from_ref(&query)), EmbedKind::Query))
        });
        group.bench_function(format!("embed/{EMBEDDER} 10 passages"), |b| {
            b.iter(|| model.embed(black_box(&docs), EmbedKind::Passage))
        });
    }
    if present(RERANKER) {
        let model = runtime
            .block_on(load_reranker(RERANKER, &root))
            .expect("reranker");
        group.bench_function(format!("rerank/{RERANKER} 10 pairs"), |b| {
            b.iter(|| model.score(black_box(&query), black_box(&docs)))
        });
    }
    if present(VERIFIER) {
        let model = runtime
            .block_on(load_verifier(VERIFIER, &root))
            .expect("verifier");
        let claim = "Borrowing keeps ownership with the caller.";
        group.bench_function(format!("verify/{VERIFIER} 1 claim x 3 premises"), |b| {
            b.iter(|| model.entailment(black_box(claim), black_box(&docs[..3])))
        });
    }
    group.finish();
}

criterion_group!(benches, models);
criterion_main!(benches);
