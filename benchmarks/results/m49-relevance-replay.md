# m49-relevance-replay

M49 dev splits: rust-learner-60, rust-synth-300 (g1), out-of-scope-45, rmcp-synth-300 (g3); mock LLM

| Model | Threshold | AUROC change [95%] | Gate accuracy | Gate AUROC | Wrong withdrawn | Right withdrawn | Answered correct | Shown incorrect | Abstention |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `ms-marco-minilm-l6` | 0.050 (shipped; rule 0.005) | baseline | 0.559 | 0.782 | 24/130 | 3/117 | 114/340 | 106/340 | 35.3% |
| `granite-reranker-english-r2` | 0.825 (fitted; rule 0.825) | +0.001 [-0.042, +0.041] | 0.611 | 0.783 | 36/130 | 2/117 | 115/340 | 94/340 | 38.5% |
| `mxbai-rerank-xsmall-v1` | 0.030 (fitted; rule 0.030) | -0.062 [-0.108, -0.019] | 0.494 | 0.720 | 8/130 | 3/117 | 114/340 | 122/340 | 30.6% |
| `jina-reranker-v1-tiny-en` | 0.595 (fitted; rule 0.595) | -0.030 [-0.070, +0.010] | 0.563 | 0.752 | 25/130 | 3/117 | 114/340 | 105/340 | 35.6% |

A fitted threshold is the largest on a 0.005 grid that withdraws at most 3 correct answers, as many as `ms-marco-minilm-l6` withdraws at its shipped threshold. The AUROC change is threshold-free, over answers both models scored, with a 2,000-resample paired bootstrap.

Paired against `ms-marco-minilm-l6`, per question; 95% bootstrap intervals, permutation p, Benjamini-Hochberg at 5% across every row.

| Model | Set | Metric | Change [95%] | n | p | BH |
| --- | --- | --- | --- | --- | --- | --- |
| `granite-reranker-english-r2` | out-of-scope | correct | +0.000 [+0.000, +0.000] | 45 | 1.000 | not significant |
| `granite-reranker-english-r2` | out-of-scope | wrong | -0.067 [-0.156, +0.000] | 45 | 0.251 | not significant |
| `granite-reranker-english-r2` | out-of-scope | answered | -0.067 [-0.156, +0.000] | 45 | 0.251 | not significant |
| `granite-reranker-english-r2` | rmcp-synth-300 | correct | +0.005 [-0.010, +0.020] | 199 | 1.000 | not significant |
| `granite-reranker-english-r2` | rmcp-synth-300 | wrong | -0.030 [-0.070, +0.010] | 199 | 0.206 | not significant |
| `granite-reranker-english-r2` | rmcp-synth-300 | answered | -0.025 [-0.070, +0.020] | 199 | 0.358 | not significant |
| `granite-reranker-english-r2` | rust-learner-60 | correct | +0.000 [+0.000, +0.000] | 28 | 1.000 | not significant |
| `granite-reranker-english-r2` | rust-learner-60 | wrong | +0.000 [+0.000, +0.000] | 28 | 1.000 | not significant |
| `granite-reranker-english-r2` | rust-learner-60 | answered | +0.000 [+0.000, +0.000] | 28 | 1.000 | not significant |
| `granite-reranker-english-r2` | rust-synth-300 | correct | +0.000 [-0.044, +0.044] | 68 | 1.000 | not significant |
| `granite-reranker-english-r2` | rust-synth-300 | wrong | -0.044 [-0.103, +0.000] | 68 | 0.248 | not significant |
| `granite-reranker-english-r2` | rust-synth-300 | answered | -0.044 [-0.118, +0.015] | 68 | 0.377 | not significant |
| `mxbai-rerank-xsmall-v1` | out-of-scope | correct | +0.000 [+0.000, +0.000] | 45 | 1.000 | not significant |
| `mxbai-rerank-xsmall-v1` | out-of-scope | wrong | +0.067 [+0.000, +0.156] | 45 | 0.247 | not significant |
| `mxbai-rerank-xsmall-v1` | out-of-scope | answered | +0.067 [+0.000, +0.156] | 45 | 0.247 | not significant |
| `mxbai-rerank-xsmall-v1` | rmcp-synth-300 | correct | +0.000 [-0.015, +0.015] | 199 | 1.000 | not significant |
| `mxbai-rerank-xsmall-v1` | rmcp-synth-300 | wrong | +0.040 [+0.010, +0.075] | 199 | 0.019 | not significant |
| `mxbai-rerank-xsmall-v1` | rmcp-synth-300 | answered | +0.040 [+0.010, +0.075] | 199 | 0.038 | not significant |
| `mxbai-rerank-xsmall-v1` | rust-learner-60 | correct | +0.000 [+0.000, +0.000] | 28 | 1.000 | not significant |
| `mxbai-rerank-xsmall-v1` | rust-learner-60 | wrong | +0.107 [+0.000, +0.250] | 28 | 0.249 | not significant |
| `mxbai-rerank-xsmall-v1` | rust-learner-60 | answered | +0.107 [+0.000, +0.250] | 28 | 0.249 | not significant |
| `mxbai-rerank-xsmall-v1` | rust-synth-300 | correct | +0.000 [-0.044, +0.044] | 68 | 1.000 | not significant |
| `mxbai-rerank-xsmall-v1` | rust-synth-300 | wrong | +0.029 [+0.000, +0.074] | 68 | 0.502 | not significant |
| `mxbai-rerank-xsmall-v1` | rust-synth-300 | answered | +0.029 [-0.029, +0.088] | 68 | 0.623 | not significant |
| `jina-reranker-v1-tiny-en` | out-of-scope | correct | +0.000 [+0.000, +0.000] | 45 | 1.000 | not significant |
| `jina-reranker-v1-tiny-en` | out-of-scope | wrong | +0.000 [-0.067, +0.067] | 45 | 1.000 | not significant |
| `jina-reranker-v1-tiny-en` | out-of-scope | answered | +0.000 [-0.067, +0.067] | 45 | 1.000 | not significant |
| `jina-reranker-v1-tiny-en` | rmcp-synth-300 | correct | +0.005 [-0.010, +0.025] | 199 | 1.000 | not significant |
| `jina-reranker-v1-tiny-en` | rmcp-synth-300 | wrong | -0.010 [-0.045, +0.025] | 199 | 0.779 | not significant |
| `jina-reranker-v1-tiny-en` | rmcp-synth-300 | answered | -0.005 [-0.040, +0.035] | 199 | 1.000 | not significant |
| `jina-reranker-v1-tiny-en` | rust-learner-60 | correct | +0.000 [+0.000, +0.000] | 28 | 1.000 | not significant |
| `jina-reranker-v1-tiny-en` | rust-learner-60 | wrong | +0.071 [+0.000, +0.179] | 28 | 0.503 | not significant |
| `jina-reranker-v1-tiny-en` | rust-learner-60 | answered | +0.071 [+0.000, +0.179] | 28 | 0.503 | not significant |
| `jina-reranker-v1-tiny-en` | rust-synth-300 | correct | -0.015 [-0.044, +0.000] | 68 | 1.000 | not significant |
| `jina-reranker-v1-tiny-en` | rust-synth-300 | wrong | -0.015 [-0.044, +0.000] | 68 | 1.000 | not significant |
| `jina-reranker-v1-tiny-en` | rust-synth-300 | answered | -0.029 [-0.074, +0.000] | 68 | 0.500 | not significant |

| Model | Verdict against the baseline |
| --- | --- |
| `granite-reranker-english-r2` | no significant loss |
| `mxbai-rerank-xsmall-v1` | no significant loss |
| `jina-reranker-v1-tiny-en` | no significant loss |
