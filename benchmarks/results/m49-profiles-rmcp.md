# o1-commercial-rmcp vs o1-default-rmcp

`lumen-lab compare --factor models`: the shipped default before M49 (`bge-small-en-v1.5`, `ms-marco-minilm-l6` at 0.05) against `configs/pipelines/commercial.yaml` (`granite-embedding-small-english-r2`, `granite-reranker-english-r2` at 0.825), each on its own index, real relevance gate, dev split, mock LLM. Runs: `benchmarks/relevance/profiles.ps1`; per-set tables in `benchmarks/results/o1-default-rmcp.md` and `o1-commercial-rmcp.md`. Paired per question; permutation p, Benjamini-Hochberg across the rows of this file.

o1-commercial-rmcp: factor models differs.

| Arm | File | Metric | Change [95%] | Permutation p | MDE | Verdict |
| --- | --- | --- | --- | --- | --- | --- |
| o1-commercial-rmcp | rmcp-synth-300-dev | correct | +0.000 [-0.030, +0.030] | 1.000 | 0.045 | not distinguishable |
| o1-commercial-rmcp | rmcp-synth-300-dev | wrong | -0.015 [-0.060, +0.030] | 0.652 | 0.061 | not distinguishable |
| o1-commercial-rmcp | rmcp-synth-300-dev | answered | -0.015 [-0.060, +0.030] | 0.661 | 0.065 | not distinguishable |
| o1-commercial-rmcp | rmcp-synth-300-dev | timings.engine_ms | +57.412 [+16.044, +105.427] | 0.003 | 63.688 | higher |
