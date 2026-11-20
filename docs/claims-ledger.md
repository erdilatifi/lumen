# Claims ledger

Every number the README states, where it comes from, what kind of label it rests on and what is known to be wrong with it. A claim is changed here first, then in the README.

Label types:

- **human-labelled**: written or checked by a person, with no model deciding the label.
- **model-judged**: decided by an LLM, an NLI model or the AI coding assistant that ran the milestone.
- **synthetic-retrieval-labelled**: gold spans written with the question by an LLM, from one passage.
- **constructed**: the label follows from how the item was built (a known edit, a known swap, an injected payload).

| # | Claim (README "Proof") | Source | Label type | Status | Known problems |
| --- | --- | --- | --- | --- | --- |
| 1 | Retrieval, Rust Book and Reference, recall@2k 0.893 | `benchmarks/results/` stage-1 rust runs, `docs/devlog/M2.md` | synthetic-retrieval-labelled | stands, as labelled | Questions and spans written by an LLM from one passage; another passage may also answer. |
| 2 | Retrieval, rmcp, recall@2k 0.803 | stage-1 rmcp runs | synthetic-retrieval-labelled | stands, as labelled | As 1. |
| 3 | 60 real questions, recall@2k 0.848, +0.094 over stock, p 0.033 | `benchmarks/results/rust-real-stage1.md`, `docs/devlog/M2.md` | human-labelled questions and answers; gold spans' author not recorded | stands; span provenance to confirm with the owner | One comparison reported; n = 59 answerable. Who picked the 67 gold spans is not written down. |
| 4 | Verifier against people, κ 0.51 / 0.81 (raw); 0.79 / 0.85 (adjudicated) | `benchmarks/results/m22-verifier-human-raw.md`; `m22-verifier-human-adjudicated.md` | human-labelled (raw); model-judged adjudication (adjudicated) | **corrected 2026-11-20** | One labeller, the owner; no second human, so label reliability is unknown. The AI assistant changed 24 labels while it could see the construction labels and checker outputs, after which labels match construction on 99 of 100; that figure is shown only beside the raw one. Raw-label run pre-registered in `docs/prereg/2026-11-20-blind-answer-audit.md` and run once at 44e3050. Its latency columns were taken on a busy machine and are not comparable. |
| 5 | Held-out answers, 2.4% / 5.0% wrong at 73% / 79% coverage | `benchmarks/results/m23-heldout-answers.md` | model-judged | **corrected 2026-11-20** | The judge is an LLM; the audit that corrected it was made by the AI assistant, not a person, as first written. Only judge "incorrect" verdicts were reviewed (judge precision on "incorrect" 6 of 13 by that review; recall unknown). The test split overlaps the confirm and sealed tiers (rust 28 / 41, rmcp 21 / 37 cases), which were read by M16, M23 and the review without a logged access, so those cases are burned for answer quality. Blind human audit of all 286 shown answers pre-registered; sheets generated at 391b0eb in `benchmarks/audit/2026-11-20-blind-answer-audit/`. Human labels pending, blocked on the owner naming two reviewers. |
| 6 | Prompt injection, success 64–89% → 0% with scrubbing | `docs/devlog/M14.md` | constructed | stands only with its caveat | Measured with the mock LLM: "success" means the payload text reached the answer, not that a model obeyed it. A real model's compliance is not measured. |
| 7 | Temporal questions, recall@1 62.3% vs 24.6% | `benchmarks/results/m21-temporal.md`, `docs/devlog/M21.md` | constructed | stands, as labelled | 61 dated rmcp releases; questions built from release metadata. |
| 8 | Span re-anchoring on real revisions: 0 false anchors in 2,457 spans whose text survives verbatim, 0.0% [0.0, 0.2] (was: 96.4–100% under six synthetic edits) | `benchmarks/results/m24-real-edit-reanchoring.md`, `docs/devlog/M24.md`; synthetic: `m14-survival.md`, `m14-survival-rmcp.md` | constructed | **corrected 2026-11-20** | Only the easy strata are scored: exact search alone is near perfect there by construction. The figure is post-hoc: it follows a fix to `remap` found on this data (2 of 2,457 before, kept in `m24-real-edit-reanchoring-prereg-code.md`). Reworded, repeated and deleted evidence (789 spans) and the pre-registered population rate and threshold await human labels, blocked on the owner naming two reviewers. The 96.4–100% synthetic figure was not reproduced on real edits and is no longer in the README. |
| 9 | Load, retrieve p95 91 ms at 1,148 req/s | `docs/devlog/M6.md` | measured | stands, as labelled | GitHub runner, mock LLM; no generation in the path. |
| 10 | Scale, 1M chunks, search p95 163 ms, 428 MB | `docs/devlog/M6.md` | measured | stands, as labelled | 999,600 chunks with a hashing embedder of the default's dimension, not real embeddings; one machine (`docs/scaling.md`). |
| 11 | Citation rot audit agrees with constructed verdicts on 2,511 / 2,511, 100% [99.8, 100] | `benchmarks/results/m25-citation-audit.md`, `docs/devlog/M25.md` | constructed | stands, as labelled | Pre-registered (`docs/prereg/2026-11-20-citation-audit.md`), no model at any step. Only the easy strata are scored: unchanged files, quotes that survive verbatim once, deleted files. Repeated text (111) and rewritten text (678) are counted, not scored; they await the M24 human labels, blocked on the owner naming two reviewers. Citations are sampled spans, not quotes people chose; renames were supplied by the harness. |

## Corrections log

| Date | Claim | Was | Now | Why |
| --- | --- | --- | --- | --- |
| 2026-11-20 | 5 | "after hand audit", "checked by hand" | "after a model-made audit", "model-judged, not human-verified" | The reviews were made by the AI coding assistant. Label files now mark them `"reviewed": "assistant"`. |
| 2026-11-20 | 4 | "100 hand-labelled, adjudicated claims" | owner labels with model adjudication; raw-label κ to follow | The adjudicator was the AI assistant and was not blind to the construction labels. |
| 2026-11-20 | 6 | no caveat in the README | mock-LLM caveat | The measurement cannot show whether a real model obeys a payload. |
| 2026-11-20 | 4 | κ 0.79 / 0.85 as the headline | κ 0.51 / 0.81 on raw owner labels as the headline, adjudicated beside it | Pre-registered secondary measurement; the headline must not rest on a model-made adjudication. |
| 2026-11-20 | 8 | "96.4–100% correct under six kinds of edit" | real-revision false-anchor count on constructed strata, human strata pending | Pre-registered Task 2: the synthetic figure must not stand unless reproduced on real revisions. |
