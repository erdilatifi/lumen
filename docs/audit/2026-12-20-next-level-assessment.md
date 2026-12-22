# Next-level assessment

Commit `b83e236`, 2026-12-20. It covers what Lumen does today, what is wrong, and what will pay off most. The build order is in `docs/plans/2026-12-20-next-level-build.md`.

Labels: **measured** (a committed file or a named run), **dev-only** (measured on development data, not a claim), **read** (seen in the code), **hypothesis** (not tested).

## 1. Short answer

1. **Redaction has no detector** for names without a title, addresses or dates of birth. That alone explains 0.311 against 0.804. More phone patterns would not fix it.
2. **Correction does not exist.** A sentence that fails the check is dropped. Dev-only, the checker rejects many true sentences: 62% are truly supported and 38% are called supported.
3. **Learning cannot loosen anything as shipped.** The label-noise charge (0.055) is above the risk cap (0.05), so no amount of evidence passes. This is deliberate and safe, and it makes several experiments no-ops.
4. **The displayed probability is poor.** Dev-only, mean Brier is 0.270, against 0.171 for quoting each dataset's own base rate. Fifty labels from a collection bring it to 0.148. No verdict has to change.
5. **Four "ties" in the scored run measure nothing.** H-C, H-D and H-I could not separate the arms, and H2 compares adapters on a weakened input.
6. **The checker is the ceiling.** Dev-only mean AUC is 0.737. Better thresholds cannot fix weak ranking.

## 2. Baseline

| Check | Result |
| --- | --- |
| `cargo test --locked -p lumen-stats -p lumen-verify -p lumen-core` (Windows) | 369 passed, 0 failed |
| `pytest` in `python/` (Windows) | 1,270 passed, 32 skipped |
| Other crates, web, SDKs | not run locally; the latest `main` CI run (50089624741) is green |
| Laptop | 5.8 GB RAM, under 1 GB free during the audit: heavy builds and model runs belong on CI |

Reproduce the audit numbers with `python benchmarks/next-level/audit.py`; the output is [`audit-2026-12-20.md`](../../benchmarks/next-level/audit-2026-12-20.md).

## 3. What is on by default

| Capability | Where | Default | Main weakness |
| --- | --- | --- | --- |
| Chunking 256/32 with context | `lumen-ingest` | on | none found here |
| Hybrid retrieval, dense 40 + BM25 40, RRF k=10 | `lumen-store`, `lumen-server` | on | published recall uses mostly synthetic questions |
| Reranker `granite-reranker-english-r2` | `lumen-models` | off | 62 ms per pair p50 (ADR 0019) |
| Relevance gate 0.825 | `answer.rs` | on | fitted on two corpora |
| Sentence checker `nli-deberta-v3-xsmall` | `lumen-verify` | on | AUC 0.737 dev-only |
| Verbatim quote, swap guard, number and name match | `claims.rs`, `exact.rs` | on | number-prefix bug, section 4 |
| Cascade, staged, partial, slots, reader, complete | `VerifyConfig` | off | opt-in |
| Combiner | `combine.rs` | inert (ADR 0021) | no probability for shipped backends |
| Strict release (only supported sentences) | `answer.rs` | on | drops, never repairs |
| Capture, blind review, label model | `lumen-store`, `lumen-stats` | on | a 2% audit gives 4 to 12 labels per collection |
| Calibration and certified cut | `lumen-stats` | runs, rarely or never promoted | section 4 |
| Re-ranker and adapters | `lumen-stats`, `lumen_lab.adapter` | never served | gate G3 refuses them |
| Redaction | `lumen-server/src/share.rs` | sharing only | section 5 |

The server depends on every library crate; the Python lab and the web UI use the HTTP API. The full map is in [`TECHNICAL_AUDIT.md`](TECHNICAL_AUDIT.md) section 2.

**Not inspected in depth:** web UI, SDKs, proxy, ingest parsers, deployment files. Nothing here makes a claim about them.

## 4. Root causes

### Confirmed

| # | Finding | Evidence | Stage |
| --- | --- | --- | --- |
| B1 | A number prefix can pass as a verbatim quote: `locate` checks only the left word boundary. | read `claims.rs:964`; fix exists, unmerged, on `claude/verify-number-guard` (`b115ab2`) | 0 |
| B2 | H-C is reported as a match although both arms are equal on every unit. PR #80 flags a constant value, not pairwise equality, so it does not catch this. | run 50022315527, `l1.json`: delta 0 in every bootstrap draw | 0 |
| B3 | H-D is reported as a match because both medians are "never". Lumen raised 0 of 15 alarms and Page-Hinkley 2 of 15. | same run, `drift.json` | 0, 6 |
| B4 | H-I starts at a recipe that already meets its target, so every arm needs 0 labels. | same run, `recipe.json` | 6 |
| B5 | `compare.errors([])` returns 0.0: no data reads as no errors. | read `capeval/compare.py` | 0 |
| B6 | 1,000 bootstrap draws are too few for a Holm level of 0.0056, whose tail holds about 3 draws. | read `capeval/stats.py` | 0 |
| B7 | The same collections recur across seeds but are resampled as if independent, so intervals are too narrow. | read `capeval/stats.py` | 0 |
| B8 | H-C's Brier and ECE exist for Lumen only. Its primary metric, balanced accuracy, is not a calibration metric. | read `capeval/h2h_l1.py` | 5 |
| B9 | No detector for untitled names, addresses, dates of birth. | read `share.rs`; recall 0 on all three | 3 |
| B10 | The redaction benchmark has 40 fixed templates, one locale, no traps, no splits, no real text. | read `h2h_redaction.py` | 2 |
| B11 | The certified cut can never loosen: charge 0.055 > cap 0.05. | read `gate.rs:10`, asserted by its own test | 5 |

### Suspected

- **H2 and H5 understate adapters.** They use one 180-word window per document. The untrained checker falls from 69.1 to 58.7 balanced accuracy on that input, so training starts from a weakened task. The preregistration says the input differs. Even on the same input the adapters lose 2.6 points, so a better input may not rescue them.
- **Drift detection lacks power at a 2% audit.** Not proven: the alarm's design, not only the label count, may be at fault. Stage 6 measures power before any redesign.
- **A stronger checker would help more than any threshold work.** Supported by the public leaderboard, not by a Lumen run.

## 5. The eight questions

| Question | Answer |
| --- | --- |
| What is weak? | Redaction recall, the checker's ranking, the displayed probability, coverage after dropping. |
| What is wrong? | B1 to B11. |
| What is statistically incorrect? | B5, B6, B7, and reading H-C, H-D and H-I as matches. |
| What is poorly evaluated? | Redaction (B10), calibration (B8), drift (B3), recipe evolution (B4), adapters (weakened input). |
| What was missed? | Repair, learned PII detection, an independent evaluator, one searchable record of failed experiments. |
| What brings the most benefit? | 1 redaction, 2 repair, 3 displayed probability, 4 a stronger optional checker. |
| What needs redesign? | The redactor (spans from several detectors, merged once), the drift and recipe benchmarks. |
| Is an approach fundamentally wrong? | Expecting per-collection learning to raise accuracy from 4 to 12 labels. Nothing can be certified at the cap below 59 error-free labels, even with no noise charge. |

## 6. Research, and the decision each finding leads to

| Finding | Source | Decision |
| --- | --- | --- |
| Presidio is a weak bar: OpenAI Privacy Filter beats it on every PII dataset tested (0.855 against 0.431 on AI4Privacy). | [32-benchmark study](https://arxiv.org/abs/2608.02616) | Beating Presidio is not enough; the rival list includes GLiNER and Privacy Filter models. |
| Learned detectors have high recall and poor precision: Privacy Filter 0.82 recall at 0.31 to 0.32 precision on medical and legal text. | same study, table 8 | Compare recall at a fixed precision floor, the same for every system. |
| Scores vary widely between datasets; on long hand-annotated documents the best GLiNER model gets 0.47. | [RedactionBench](https://arxiv.org/abs/2606.18782) | Test on human-annotated text as well as generated text. |
| TAB: 1,268 human-annotated court cases, MIT. | [TAB](https://github.com/NorskRegnesentral/text-anonymization-benchmark) | The human-annotated hidden test. |
| OpenMed-PII Small (44M, DeBERTa-v3-small, Apache-2.0, trained on CC BY 4.0 data) and knowledgator GLiNER edge (Apache-2.0, 46 MB int8) run on a CPU. | [comparison PR](https://github.com/asanderson/llm-redact/pull/104), [edge card](https://huggingface.co/knowledgator/gliner-pii-edge-v1.0) | Candidates for the learned detector. The token classifier is preferred: Lumen already runs that encoder family. |
| Wrong revisions came from evidence about a nearby relation or event; with a deterministic validator, 180 answers were helped and 8 hurt. | [CounterRefine](https://arxiv.org/abs/2603.16091) | Deterministic checks run before the verifier. |
| An editor can reach full attribution by copying the document, so preservation must be measured. | [RARR](https://arxiv.org/abs/2210.08726) | Score whether a repair still answers the question. |
| PAVE's large gain came with answers shrinking from 71 to 2 tokens. | [PAVE](https://arxiv.org/abs/2603.20673) | Report answer length and completeness next to support. |
| Small checkers reach 75.0 (MiniCheck-T5, 0.8B) and 75.6 (FactCG, 0.4B) on the AggreFact test set. | [leaderboard](https://llm-aggrefact.github.io/) | Independent evaluator: MiniCheck-T5. FactCG: an optional larger tier; its input framing was fixed on 2026-12-22 and it has not been rescored. |

The repair papers release after one pass without re-verification. Lumen's loop re-verifies, which creates a risk they do not discuss: **retrying against an imperfect checker selects its mistakes**. An unchanged threshold therefore does not keep the release risk unchanged. The plan caps attempts, adds checks the generator cannot talk its way past, and measures the released error rate with a different model and with people.

## 7. Risks

- **Human labels.** The final repair claim needs blind human labels. There is one labeller, the owner. Until that sheet is filled, repair results are "measured by an independent model", not "human-verified".
- **Generator.** Rewriting needs a real model. Tests use a small open model on free CI runners; results do not transfer to other models without a rerun.
- **Memory.** A redaction model must fit beside the checker in the 5.8 GB tier.
- **Licences.** AggreFact is CC-BY-ND and RAGTruth passages come from MS MARCO, so no shipped number may be fitted on them (ADR 0019).
