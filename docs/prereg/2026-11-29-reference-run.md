# Pre-registration: the reference run on the lock split (T9)

- Date: 2026-11-29
- Status: registered before the lock split is read. No verifier has run on lock, and no lock answer, label or count has been inspected.
- Spec: `docs/specs/phase-08-certification.md` (sections 4.10 and 4.11) and its review. Roadmap: Phase 8, T9 as re-scoped in `docs/prereg/2026-11-23-ragtruth-reference.md` and ledger row 25.
- Analysis code: `lumen-lab cascade-primary --split lock` and `lumen-lab t9` in `python/lumen_lab/t9.py` and `cli.py`, tested on synthetic data in `python/tests/test_t9.py` before this file was committed.
- Deviations: logged at the end of this file, dated, with the reason. Nothing above the deviations section changes after this commit.

## Commitments

- config_sha256: `cbe866943252e3b767f30e73f7c8738a95ed12783521eb7e8b400656304a716e`
- The hash is the SHA-256 of `benchmarks/cascade/config.json`, the same configuration as the calibration read: both backend weight hashes, band `[0.3, 0.9)`, path, grid, presets, m_u and the support rule.
- calibration_read: `ec4c1e39d2fc42f2858b7aaef472c3525504850e0dd11be3131a213a01e66103`
- milestone: `phase-8-reference-run`
- threshold: `1.00`
- The threshold is the last grid point the calibration fixed sequence passed for the cascade path at `certified`. The sequence stopped at its first step, so the frozen threshold is the first grid point. It is not refit on lock.
- The verifier is frozen: the binary is `target/cascade/lumen.exe`, built from 9845bd5, the build used for the calibration cascade run. No file under `crates/` changed after that build.

## Read

Run once:

1. `lumen-lab reference-export --split lock --purpose phase-8-reference-run --milestone phase-8-reference-run --prereg docs/prereg/2026-11-29-reference-run.md --out python/runs/reference-run/lock.jsonl`.
2. `lumen-lab cascade-primary --split lock --records python/runs/reference-run/lock.jsonl --out python/runs/reference-run/primary.jsonl` keeps the 360 primary answers and their requests.
3. One run with `benchmarks/cascade/run.ps1`, label `cascade`, backend `nli-deberta-v3-xsmall`, assurance `high`, escalating the band to `nli-deberta-v3-small`, in the background.
4. `lumen-lab t9 --records python/runs/reference-run/primary.jsonl --reports <the cascade reports> --prereg docs/prereg/2026-11-29-reference-run.md` writes `benchmarks/reference/t9.json` and `t9.md`.

## Analysis

Over the 360 primary answers:

- Support per sentence is the score when the verdict is supported or uncertain and the score minus one otherwise, clamped at zero. Sentences that are not checkable are left out. An answer is released if any sentence has support at or above the threshold. A released answer is an error if any released sentence is labelled unsupported.
- One Clopper-Pearson upper bound on the error rate among released answers, at the full δ: this is a single hypothesis at a fixed threshold, so no split of δ is needed.
- T9 is the `certified` preset (α = 5%, δ = 5%). It is met if the binomial test certifies the target α(1 − m_u) at assumed m_u = 0. Rows for m_u = 0.05 and 0.10 are the sensitivity table, and each row states the α that would be certifiable, upper / (1 − m_u).
- `high` (α = 1%, δ = 1%) is reported beside it as descriptive only. 360 answers cannot certify it.
- m_u is assumed, not measured. RAGTruth labels have no controls.
- Label type: `external human-labelled`, lock split, primary answers. These numbers are confirmatory for this design. Anything computed after seeing them is labelled exploratory.
- T9 is reported as met or missed with the numbers either way, and the ledger rows are added either way. The calibration result (1 error in 48 released at threshold 1.00) suggests "not certifiable at `certified`" is the likely outcome.

## Deviations

None.
