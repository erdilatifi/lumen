# o1-commercial-rust vs o1-default-rust

`lumen-lab compare --factor models`: the shipped default before M49 (`bge-small-en-v1.5`, `ms-marco-minilm-l6` at 0.05) against `configs/pipelines/commercial.yaml` (`granite-embedding-small-english-r2`, `granite-reranker-english-r2` at 0.825), each on its own index, real relevance gate, dev split, mock LLM. Runs: `benchmarks/relevance/profiles.ps1`; per-set tables in `benchmarks/results/o1-default-rust.md` and `o1-commercial-rust.md`. Paired per question; permutation p, Benjamini-Hochberg across the rows of this file.

o1-commercial-rust: factor models differs.

| Arm | File | Metric | Change [95%] | Permutation p | MDE | Verdict |
| --- | --- | --- | --- | --- | --- | --- |
| o1-commercial-rust | out-of-scope-rmcp | correct | +0.000 [+0.000, +0.000] | 1.000 | 0.000 | not distinguishable |
| o1-commercial-rust | out-of-scope-rmcp | wrong | +0.000 [+0.000, +0.000] | 1.000 | 0.000 | not distinguishable |
| o1-commercial-rust | out-of-scope-rmcp | answered | +0.000 [+0.000, +0.000] | 1.000 | 0.000 | not distinguishable |
| o1-commercial-rust | out-of-scope-rmcp | timings.engine_ms | -63.925 [-250.107, +52.352] | 0.784 | 243.528 | not distinguishable |
| o1-commercial-rust | out-of-scope-rust | correct | +0.000 [+0.000, +0.000] | 1.000 | 0.000 | not distinguishable |
| o1-commercial-rust | out-of-scope-rust | wrong | -0.033 [-0.100, +0.000] | 1.000 | 0.093 | not distinguishable |
| o1-commercial-rust | out-of-scope-rust | answered | -0.033 [-0.100, +0.000] | 1.000 | 0.093 | not distinguishable |
| o1-commercial-rust | out-of-scope-rust | timings.engine_ms | +26.834 [-4.944, +63.262] | 0.146 | 49.620 | not distinguishable |
| o1-commercial-rust | rust-learner-60-dev | correct | -0.036 [-0.214, +0.107] | 1.000 | 0.227 | not distinguishable |
| o1-commercial-rust | rust-learner-60-dev | wrong | +0.036 [-0.107, +0.214] | 1.000 | 0.227 | not distinguishable |
| o1-commercial-rust | rust-learner-60-dev | answered | +0.000 [+0.000, +0.000] | 1.000 | 0.000 | not distinguishable |
| o1-commercial-rust | rust-learner-60-dev | timings.engine_ms | +107.640 [+28.681, +243.007] | 0.000 | 177.152 | higher |
| o1-commercial-rust | rust-synth-300-dev | correct | -0.015 [-0.074, +0.044] | 1.000 | 0.093 | not distinguishable |
| o1-commercial-rust | rust-synth-300-dev | wrong | -0.029 [-0.118, +0.044] | 0.727 | 0.117 | not distinguishable |
| o1-commercial-rust | rust-synth-300-dev | answered | -0.044 [-0.118, +0.029] | 0.450 | 0.109 | not distinguishable |
| o1-commercial-rust | rust-synth-300-dev | timings.engine_ms | +107.716 [+68.714, +172.412] | 0.000 | 78.755 | higher |
