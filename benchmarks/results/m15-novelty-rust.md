# m15-novelty-rust

Gold characters per retrieval channel (top 20, rerank off) on rust g1 dev.

| Set | Channel | Questions | Gold chars covered | Unique gold chars | Questions with unique gold | Redundancy |
| --- | --- | --- | --- | --- | --- | --- |
| rust-learner-60 dev | bm25 | 23 | 86.6% | 0.0% | 0.0% | 39.9% |
| rust-learner-60 dev | dense | 23 | 97.5% | 10.9% | 13.0% | 42.2% |
| rust-synth-300 dev | bm25 | 62 | 90.1% | 8.3% | 9.7% | 36.2% |
| rust-synth-300 dev | dense | 62 | 88.5% | 6.6% | 6.5% | 38.1% |
