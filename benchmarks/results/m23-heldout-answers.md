# M23 held-out answers

Answers from the current pipeline on the test split, which no change was tuned on, against the v1 run from M16. The v1 rmcp run covers 145 of the 205 rmcp test questions, so paired tests use the questions both runs answered; on the 117 answerable ones among them the current pipeline shows 81.2%, v1 43.6%.

- Generator: `gemini/gemini-3.5-flash-lite`. Judge: `groq/qwen/qwen3.8-27b`, which sees the question, the reference answer and the gold evidence span.
- Coverage: answerable questions shown. Wrong of returned: incorrect answers plus answers given to unanswerable questions, over everything returned. Intervals are 95% Wilson; paired tests are McNemar against v1.
- Target: at most 5% wrong at 70% coverage or more.

```bash
cd python
uv run lumen-lab stage2 --collection rust --eval-set rust-synth-300 --splits test --name rust-synth-stage2-m23-test --generator gemini --judge groq
uv run lumen-lab stage2 --collection rmcp --eval-set rmcp-synth-300 --splits test --name rmcp-synth-stage2-m23-test --generator gemini --judge groq
uv run lumen-lab audit-unanswerable --collection rust --eval-set rust-synth-300 --provider groq
uv run lumen-lab audit-unanswerable --collection rmcp --eval-set rmcp-synth-300 --provider groq
uv run lumen-lab stage2-report --runs rust-synth-stage2-m23-test --baseline rust-synth-stage2 --collection rust --eval-set rust-synth-300 --audit ../benchmarks/labels/unanswerable-audit.jsonl --judge-audit ../benchmarks/labels/judge-audit.jsonl
uv run lumen-lab stage2-report --runs rmcp-synth-stage2-m23-test --baseline rmcp-synth-stage2 --collection rmcp --eval-set rmcp-synth-300 --audit ../benchmarks/labels/unanswerable-audit.jsonl --judge-audit ../benchmarks/labels/judge-audit.jsonl
```

Label provenance: every verdict here is model-judged. The judge is an LLM, and the audit that corrects it was made by an LLM coding assistant. No number on this page is human-verified; a blind human audit of all 286 shown answers is pre-registered in `docs/prereg/2026-11-20-blind-answer-audit.md`. The audit covered only answers the judge called incorrect, so judge errors in the other direction are not counted.

Each report prints two tables. The first is strict: every label and judge verdict as generated. The second is audited:

- Questions labelled unanswerable whose answer is in the corpus are left out. An LLM read the closest passages from the whole corpus for each one, and every hit was reviewed against the source by the AI coding assistant that ran the milestone, not by a person (`benchmarks/labels/unanswerable-audit.jsonl`, rows marked `"reviewed": "assistant"`). Of 28 such questions per corpus, 13 (rust) and 14 (rmcp) are answered in the corpus.
- Every shown answer the judge called incorrect was reviewed against the source code or text by the same AI assistant, and its verdict replaces the judge's (`benchmarks/labels/judge-audit.jsonl`, with the file and line for each). 13 verdicts were reviewed and 7 changed. The judge only sees the reference, so it marks true details that the reference leaves out as invented.

## Summary

| Corpus | Coverage | Wrong of returned, strict | Wrong of returned, audited | Shown and correct vs v1 |
| --- | --- | --- | --- | --- |
| Rust Book and Reference | 73.2% [60.4, 83.0] (v1 44.6%) | 18.4% | **2.4%** [0.4, 12.6] (1 of 41) | 17 vs 0, p 1.5e-05 |
| rmcp code base | 78.5% [71.9, 83.9] (v1 43.6% of its 117; now 81.2% of those) | 15.1% | **5.0%** [2.4, 9.9] (7 of 141) | 40 vs 4, p 1.7e-08 |

The remaining wrong answers on rmcp are of two kinds. Five name a neighbouring item from the same passage (`InputResponses` for `RequestState`, `CallToolRequestMethod` for `CallToolRequestParams`, the server's 1,000 ms poll default for the example client's 500 ms fallback); each sentence is supported by its evidence, so the verifier passes it. Two answer a nearby question when the asked one has no answer (the Dev Container "reopen" command for "rebuild", a protocol version for the date SEP-2567 was introduced).

## Rust

| Run | Cases | Shown of answerable | Correct of shown | Incorrect of shown | Unanswerable shown | Wrong of returned | Held, judged correct |
| --- | --- | --- | --- | --- | --- | --- | --- |
| rust-synth-stage2-m23-test | 84 | 41/56 = 73.2% [60.4%, 83.0%] | 38/41 = 92.7% [80.6%, 97.5%] | 1/41 = 2.4% [0.4%, 12.6%] | 8/28 | 9/49 = 18.4% [10.0%, 31.4%] | 6 |
| rust-synth-stage2 | 84 | 25/56 = 44.6% [32.4%, 57.6%] | 21/25 = 84.0% [65.3%, 93.6%] | 0/25 = 0.0% [0.0%, 13.3%] | 4/28 | 4/29 = 13.8% [5.5%, 30.6%] | 20 |

| Run against rust-synth-stage2 | Paired cases | Outcome | Only run | Only baseline | McNemar p |
| --- | --- | --- | --- | --- | --- |
| rust-synth-stage2-m23-test | 84 | shown and correct | 17 | 0 | 1.53e-05 |
| rust-synth-stage2-m23-test | 84 | shown and wrong | 7 | 2 | 0.18 |

Audited: questions labelled unanswerable but answered in the corpus, left out: 13 (13 reviewed against the source); judge verdicts reviewed against the source: 1, changed: 0. Reviews are model-made, not human-verified.

| Run | Cases | Shown of answerable | Correct of shown | Incorrect of shown | Unanswerable shown | Wrong of returned | Held, judged correct |
| --- | --- | --- | --- | --- | --- | --- | --- |
| rust-synth-stage2-m23-test | 71 | 41/56 = 73.2% [60.4%, 83.0%] | 38/41 = 92.7% [80.6%, 97.5%] | 1/41 = 2.4% [0.4%, 12.6%] | 0/15 | 1/41 = 2.4% [0.4%, 12.6%] | 6 |
| rust-synth-stage2 | 71 | 25/56 = 44.6% [32.4%, 57.6%] | 21/25 = 84.0% [65.3%, 93.6%] | 0/25 = 0.0% [0.0%, 13.3%] | 0/15 | 0/25 = 0.0% [0.0%, 13.3%] | 20 |

| Run against rust-synth-stage2 | Paired cases | Outcome | Only run | Only baseline | McNemar p |
| --- | --- | --- | --- | --- | --- |
| rust-synth-stage2-m23-test | 71 | shown and correct | 17 | 0 | 1.53e-05 |
| rust-synth-stage2-m23-test | 71 | shown and wrong | 1 | 0 | 1 |

## rmcp

| Run | Cases | Shown of answerable | Correct of shown | Incorrect of shown | Unanswerable shown | Wrong of returned | Held, judged correct |
| --- | --- | --- | --- | --- | --- | --- | --- |
| rmcp-synth-stage2-m23-test | 205 | 139/177 = 78.5% [71.9%, 83.9%] | 116/139 = 83.5% [76.4%, 88.7%] | 10/139 = 7.2% [4.0%, 12.7%] | 13/28 | 23/152 = 15.1% [10.3%, 21.7%] | 24 |
| rmcp-synth-stage2 | 145 | 51/117 = 43.6% [34.9%, 52.6%] | 44/51 = 86.3% [74.3%, 93.2%] | 2/51 = 3.9% [1.1%, 13.2%] | 5/28 | 7/56 = 12.5% [6.2%, 23.6%] | 44 |

| Run against rmcp-synth-stage2 | Paired cases | Outcome | Only run | Only baseline | McNemar p |
| --- | --- | --- | --- | --- | --- |
| rmcp-synth-stage2-m23-test | 145 | shown and correct | 39 | 4 | 3.11e-08 |
| rmcp-synth-stage2-m23-test | 145 | shown and wrong | 15 | 1 | 0.000519 |

Audited: questions labelled unanswerable but answered in the corpus, left out: 14 (14 reviewed against the source); judge verdicts reviewed against the source: 12, changed: 7. Reviews are model-made, not human-verified.

| Run | Cases | Shown of answerable | Correct of shown | Incorrect of shown | Unanswerable shown | Wrong of returned | Held, judged correct |
| --- | --- | --- | --- | --- | --- | --- | --- |
| rmcp-synth-stage2-m23-test | 191 | 139/177 = 78.5% [71.9%, 83.9%] | 118/139 = 84.9% [78.0%, 89.9%] | 5/139 = 3.6% [1.5%, 8.1%] | 2/14 | 7/141 = 5.0% [2.4%, 9.9%] | 24 |
| rmcp-synth-stage2 | 131 | 51/117 = 43.6% [34.9%, 52.6%] | 45/51 = 88.2% [76.6%, 94.5%] | 0/51 = 0.0% [0.0%, 7.0%] | 1/14 | 1/52 = 1.9% [0.3%, 10.1%] | 44 |

| Run against rmcp-synth-stage2 | Paired cases | Outcome | Only run | Only baseline | McNemar p |
| --- | --- | --- | --- | --- | --- |
| rmcp-synth-stage2-m23-test | 131 | shown and correct | 40 | 4 | 1.71e-08 |
| rmcp-synth-stage2-m23-test | 131 | shown and wrong | 7 | 1 | 0.0703 |

## Note (2026-11-22)

These answers were graded on the full draft, not the shown text. In strict mode Lumen shows only the sentences the verifier marked supported, so the shown answer can be shorter than what was graded. M55 regraded the shown text with the same judge where the freeze allows it (`answer-quality-shown-regrade.md`): 14 shown M23 answers differ from their draft. 6 are rmcp dev-tier rows, and 5 of the 6 fall from correct to partial. The other 8 are confirm and sealed rows, which the evaluation freeze keeps unread; regrading them is an owner decision. The tables on this page are not recomputed. From 2026-11-22 the lab grades the shown text (`python/lumen_lab/shown.py`).
