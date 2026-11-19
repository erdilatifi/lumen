use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use lumen_core::fusion::reciprocal_rank_fusion;
use lumen_core::pack::{PackItem, pack};

fn ranked_lists() -> Vec<Vec<String>> {
    (0..2)
        .map(|l| {
            (0..40)
                .map(|i| format!("chunk-{}", (i * (l + 3)) % 60))
                .collect()
        })
        .collect()
}

fn pack_items() -> Vec<PackItem> {
    (0..20i64)
        .map(|i| {
            let start = i as usize * 200;
            PackItem {
                chunk_id: format!("c{i}"),
                document_id: format!("d{}", i % 5),
                revision: 1,
                ordinal: i,
                start,
                end: start + 400,
                text: "word ".repeat(80),
                tokens: 100,
                score: 1.0 / (i as f32 + 1.0),
            }
        })
        .collect()
}

fn stages(c: &mut Criterion) {
    let lists = ranked_lists();
    c.bench_function("fusion/rrf 2 lists x 40", |b| {
        b.iter(|| reciprocal_rank_fusion(black_box(&lists), 10.0))
    });
    let items = pack_items();
    c.bench_function("pack/20 chunks into 2000 tokens", |b| {
        b.iter(|| pack(black_box(&items), 2000))
    });
}

criterion_group!(benches, stages);
criterion_main!(benches);
