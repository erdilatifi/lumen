# Pre-registration: RAGTruth QA reference splits and fit baseline

- Date: 2026-11-23
- Status: registered before the freeze, before any split exists and before any verifier score on RAGTruth.
- Spec: `docs/specs/phase-03-reference-data.md`. Roadmap: Phase 3, G17, T9.
- Analysis code: `lumen-lab reference-*` in `python/lumen_lab/reference.py`, written and tested on synthetic records before this file was committed.
- Deviations: logged at the end of this file, dated, with the reason. Nothing above the deviations section changes after this commit.

## Commitments

- salt_sha256: `5d45cae7b324c1d95afde20fdd1d0dc1edbaf7b42d256ffcbc932e28344fceae`
- The salt is a `secrets.token_hex(16)` value kept outside git. `reference-freeze` refuses any other salt and writes the salt into the manifest.
- Lock milestone: `phase-8-reference-run`. A lock read is allowed only at that milestone, through a pre-registration that names it, once.

## Data

- RAGTruth (Niu et al., ACL 2024), `ParticleMedia/RAGTruth` at commit `c103204b9ce28d6bbad859304bf30de72b8ed8fe`, files `dataset/response.jsonl` and `dataset/source_info.jsonl`, pinned by size and SHA-256 in `reference.py`.
- QA task only, every response kept whatever its `quality` flag. Label type `external human-labelled`. Labels are never edited.
- Known before this registration, from counts only: 989 question groups, 5,934 answers, 0 merges by question, 0 by passage set. No verifier has run on any of it.

## Splits

- Unit: question group (union of `source_id`, normalised question and passage-set hash). One primary response per group, the smallest `sha256(salt + ":primary:" + id)`.
- Sizing: the floor rule at c_plan = 0.2. `high` needs 2,640 groups per held-out split and cannot be met. The plan is `certified`: 360 groups each for lock and calibration, the remaining 269 groups for fit.
- T9 is re-scoped from `high` to `certified` on this data.
- Assignment: groups ordered by `sha256(salt + ":" + key)`, lock filled first, then calibration, then fit.

## Fit baseline (Phase 3)

Run once, on fit only:

1. `reference-export --split fit` writes records and `lumen-verify/0.1` requests.
2. `lumen verify` at this commit, default pipeline (`nli-deberta-v3-xsmall`), Phase 2 thresholds and margin unchanged. A second run uses the lexical backend from `benchmarks/reference/lexical/configs`.
3. `reference-baseline` reports, for each run:
   - answer AUROC (answer score = minimum support over checkable sentences, −2 if none; label = any span with a letter or digit);
   - sentence AUROC over checkable sentences (label = overlap with a span that contains a letter or digit);
   - support score = report score for `supported` and `uncertain`, score − 1 for `partial`, `unsupported` and `contradicted`;
   - risk-coverage on t ∈ {0.05, 0.10, …, 1.00}: released if some checkable sentence has support ≥ t, error if such a sentence is labelled unsupported;
   - the verdict operating point (released if any sentence is `supported`), with a Clopper-Pearson 95% upper bound on primary responses only;
   - coverage at risk ≤ 5% and ≤ 1%, threshold selected on fit, descriptive only, re-selected inside each bootstrap resample;
   - base rates, unchecked-sentence counts and score mass below zero.
4. Intervals: cluster bootstrap over question groups, 2,000 resamples, seed 7, 95% percentile.

Every fit number is exploratory and carries the label type `external human-labelled`. No number is computed on calibration or lock in Phase 3.

## Later use (Phases 5–8)

- Fit may be read again for model selection without a new pre-registration.
- A calibration read needs its own committed pre-registration that fixes the method, the LTT threshold grid and its order before the read.
- The lock read happens once, at `phase-8-reference-run`, with a committed pre-registration that names that milestone and fixes every threshold before the read.
- Thresholds fitted on these labels are not shipped until the owner decides on the MS MARCO terms (non-commercial research use).

## Deviations

### 2026-11-23: beacon and code commitments, per-passage grouping, added controls

Made before the freeze, before any split exists and before any verifier score on RAGTruth. Reason: spec drafts 3 and 4 (`docs/specs/phase-03-reference-data-review.md`, passes 2 and 3) closed salt grinding, stale code and length confounding.

Commitments added. Together with `salt_sha256` above they are anchored to the commit that adds this entry:

- beacon_round: `6665451`
- code_sha256: `d41ddd8c753a4960a0c84742a552f2c2434767f09b8ac86ce341e14eb174503c`

- The salt is no longer the secret itself. It is `sha256(secret + ":" + randomness)`, where the randomness is drand round 6665451 of the default chain, published at 2026-11-23 00:42:30 UTC, after this commit. The secret still must match `salt_sha256`.
- `code_sha256` is the hash of `python/lumen_lab/reference.py` (line endings normalised) that will run the freeze. The freeze refuses other code.
- Grouping now hashes each passage on its own instead of the passage set. From counts only: 984 question groups, 5,934 answers, 0 merges by question, 5 by passage, largest group 3 sources. The plan stays `certified` with 360 groups each for lock and calibration; fit has the remaining 264 groups, not 269.
- Calibration is read once in total, not once per configuration. A lock read needs a calibration read under the same `config_sha256`.
- Added to the fit baseline, all exploratory: the supported-only risk-coverage curve beside the hypothetical one; controls that prefer shorter answers by sentence count and by characters; answer AUROC within sentence-count bins (0–2, 3–4, 5+), within generating model and for each model; the dropped share of every bootstrap estimate. An answer AUROC is never quoted without the length control beside it.
