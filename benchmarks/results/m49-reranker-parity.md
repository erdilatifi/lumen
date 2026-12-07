# m49-reranker-parity

The int8 ONNX weights Lumen downloads against the upstream PyTorch checkpoints, on the 136 pairs of `benchmarks/relevance/parity-pairs.jsonl` (`lumen-lab rerank-pairs`: 53 learner questions with their gold passage, the same questions with the next question's passage, and the 30 rust out-of-scope questions with a learner passage). Lumen scores with `lumen lab rerank`; the reference is `transformers` 5.26.0 on `torch` 2.15.0 CPU, sigmoid of the single logit, truncation at 512 tokens. The rule, fixed before the run: Spearman ≥ 0.99 and the largest absolute score gap ≤ 0.05.

Run: `machine-checks.yml` job `reranker-parity`, https://github.com/erdilatifi/lumen/actions/runs/47704038088 (ubuntu-latest).

| Lumen id | int8 file | Upstream checkpoint | Spearman | Max gap | Mean gap | Rule |
| --- | --- | --- | --- | --- | --- | --- |
| `granite-reranker-english-r2` | `keisuke-miyako/granite-embedding-reranker-english-r2-onnx-int8` @ `f2baad9a` | `ibm-granite/granite-embedding-reranker-english-r2` @ `d09d3d69` | 0.993 | 0.020 | 0.006 | passed |
| `ms-marco-minilm-l6` (control) | `Xenova/ms-marco-MiniLM-L-6-v2` @ `a0914435` | `cross-encoder/ms-marco-MiniLM-L6-v2` @ `233902d2` | 0.999 | 0.159 | 0.006 | missed: max gap |

The community conversion of the granite reranker follows IBM's checkpoint within the rule. The current default's int8 file orders the pairs the same way as its checkpoint but moves at least one score by 0.159; its mean gap equals the granite file's.
