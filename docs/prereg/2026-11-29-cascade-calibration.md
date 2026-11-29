# Pre-registration: cascade on the calibration split

- Date: 2026-11-29
- Status: registered before the calibration split is read. No verifier has run on calibration.
- Spec: `docs/specs/phase-07-cascade-high.md` (sections 4.7 to 4.9) and its review. Roadmap: Phase 7, T5.
- Analysis code: `lumen-lab cascade-primary` and `cascade-report` in `python/lumen_lab/cascade.py` and `cli.py`, and `lumen stats ltt` in `crates/lumen-cli/src/stats.rs`, all tested on synthetic data before this file was committed.
- Deviations: logged at the end of this file, dated, with the reason. Nothing above the deviations section changes after this commit.

## Commitments

- config_sha256: `cbe866943252e3b767f30e73f7c8738a95ed12783521eb7e8b400656304a716e`
- The hash is the SHA-256 of `benchmarks/cascade/config.json`: both backend weight hashes, band, path, grid, presets, m_u and the support rule.
- grid: `1.00, 0.95, 0.90, 0.85, 0.80, 0.75, 0.70, 0.65, 0.60, 0.55, 0.50, 0.45, 0.40, 0.35, 0.30, 0.25, 0.20, 0.15, 0.10, 0.05`
- The band `[0.3, 0.9)` was chosen on the fit split by the spec's section 4.2 rule (`benchmarks/cascade/band.json`) and is not changed after this read.
- The cascade path is bound for the Phase 8 lock read. The xsmall-only LTT table is descriptive and is not eligible for it.

## Read

Run once:

1. `lumen-lab reference-export --split calibration --purpose phase-7-cascade --prereg docs/prereg/2026-11-29-cascade-calibration.md --out python/runs/cascade/calibration.jsonl`.
2. `lumen-lab cascade-primary --records python/runs/cascade/calibration.jsonl` keeps the 360 primary answers and their requests.
3. Three runs in sequence with `benchmarks/cascade/run.ps1` on a release build of this commit, in the background, one at a time:
   - `xsmall`: `nli-deberta-v3-xsmall`, assurance `standard`;
   - `small`: `nli-deberta-v3-small`, assurance `standard`;
   - `cascade`: `nli-deberta-v3-xsmall` with assurance `high`, escalating the band to `nli-deberta-v3-small`.
4. `lumen-lab cascade-report` with the three reports and timings.

## Analysis

Over the checkable sentences of the 360 primary answers:

- Sentence AUROC for each run with a question-group cluster bootstrap (2,000 resamples, seed 7). Cascade minus small AUROC with a paired cluster interval. Escalated share. p50 and p95 per run; the large backend's load time is reported apart.
- T5 latency is met if cascade p50 ≤ 3 × xsmall p50.
- T5 accuracy is met if cascade AUROC ≥ `nli-deberta-v3-small` AUROC − 0.02, by point estimate; the interval is reported beside it.
- LTT with `fixed_sequence` along the diagonal path at `high` (α = 1%, δ = 1%) and `certified` (α = 5%, δ = 5%), each at δ/2, against α(1 − m_u) for m_u ∈ {0, 0.05, 0.10}. `high` needs at least 528 released answers with no error; 360 cannot reach it, and that is reported as "not certifiable at `high` on this split".
- Label type: `external human-labelled`, calibration split, primary answers. These numbers are confirmatory for this design. Anything computed after seeing them is labelled exploratory.
- T5 is reported as met or missed with the numbers either way.

## Deviations

None.
