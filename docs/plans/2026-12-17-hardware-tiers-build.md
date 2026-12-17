# Plan: hardware tiers, build brief (2026-12-17)

Status: plan. For the build step (Sonnet). Spec: `docs/design/self-learning-hardware-tiers.md` (the addendum, "A"), preregistration `docs/prereg/2026-12-17-hardware-tiers.md` ("P"). Rules: no comments in code; `rustfmt` and `clippy -D warnings`; `ruff` and `mypy`; `thiserror` in libraries; DCO-signed conventional commits; no AI attribution; never commit `CLAUDE.md`, `PLAN.md` or `.claude/`. Never change an existing gate threshold, floor or preregistered check. Long builds run in the background, cargo capped at 4 jobs, Docker stopped for big Rust builds. Never touch PR #16.

## Order and PRs

The build is three PRs, each green before the next starts. The laptop must keep passing everything at every step (P, HT0).

1. **PR 1, the tier layer (Rust).** Section 1. Merges first. HT0 harness (section 5) lands in the same PR.
2. **PR 2, tier-scaled learning (Python).** Sections 2 and 3, plus `lumen profile --json` consumed from PR 1.
3. **PR 3, capeval and the evaluation runs.** Sections 4 and 6. The recorded runs wait for the preconditions of P (P0 to P4), and the GPU arms wait for the owner to store the token in Kaggle's secret store (D1 is decided).

The per-feature tracks of A section 8 (embedder, vector index and cache, ingest, re-ranker, `lumen-verify` checker, answer composition, server) are not in this brief. Each is its own later track, and each must satisfy HT0 and write its own preregistration first.

## 1. PR 1: the tier layer (Rust)

**Reuse `lumen_models::Profile`. Do not add a second tier type.**

Files:

- `crates/lumen-models/src/tier.rs` (new). Public items:
  - `Accelerator { kind: AcceleratorKind, name: String, vram_mb: Option<u64> }` and `AcceleratorKind { None, Cuda }`.
  - `AcceleratorSource` (Auto, Config, Env, Flag), mirroring `ProfileSource`.
  - `Accelerator::detect(hw: &Hardware) -> Accelerator`: `Cuda` when `hw.execution_providers` contains `CUDAExecutionProvider`; name and VRAM from `nvidia-smi --query-gpu=name,memory.total --format=csv,noheader,nounits` run with a 2-second timeout (no new dependency), `None` when the query fails (an unknown VRAM never promotes). The pinned `ort` (`=2.0.0-rc.15`, default features) lists no CUDA provider, so every shipped binary reports `none`; a `cuda` cargo feature that enables the `ort` CUDA provider is optional and out of this PR unless the owner asks, and the evaluation GPU arms do not need it (they use `torch`).
  - `effective_class(profile: Profile, accel: &Accelerator, host_ram_mb: Option<u64>) -> Profile`: the rule of A 2.2 (host RAM at least 8,192 MiB; VRAM at least 6,144 / 12,288 / 24,576 MiB map to `standard` / `workstation` / `server`; result is the larger of the profile and the VRAM class).
  - `LearnEnvelope { ram_mb, cpus, parallel_jobs, base: BaseId, modes: &'static [Mode], precision, labels_cap, rehearsal_cap, candidates: usize, trigger_tokens: usize }` and `Profile::learn_envelope(self) -> LearnEnvelope` with exactly the table of A 3.1. `lite` returns the values the trainer uses today (read them from `python/lumen_lab/adapter/` and from `gate.py`; do not retype from the table).
  - `BaseId { Xsmall, Small, Base, Large }` with `repo()` and `licence_status()`: `Shipped` for xsmall and small, and `Cleared` for base and large (ADR 0019, amended 2026-12-17, decision D2). `Cleared` means the licence allows it, not that it is downloaded by default: a base is fetched only when a deployment's tier and configuration select it.
- `crates/lumen-models/src/hardware.rs`: add `accelerator: Accelerator` to `Hardware` (set in `detect`). Update the constructors and tests that build `Hardware` by hand.
- `crates/lumen-models/src/profile.rs`: add the accelerator and its source to `System` and `resolve` (flag, then `LUMEN_ACCEL`, then config, then auto, same order as the profile). `ProfileSettings` and `Profile::select` stay as they are.
- `crates/lumen-models/src/lib.rs`: export the new items.
- `crates/lumen-cli/src/main.rs`: global `--accel none|cuda` next to `--profile`; a new `lumen profile [--json]` command printing profile, source, accelerator, effective class, envelope and settings; the `lumen doctor` profile line gains the accelerator and the effective class.
- `crates/lumen-cli/src/settings.rs`: add `("accel", "LUMEN_ACCEL", Kind::Accel)` to `KEYS` (the array length changes to 17) and its parsing, validation and `lumen settings` output, with the same precedence and typed-value handling as `profile`.
- `docs/book/src/configuration.md`: the `accel` key, `LUMEN_ACCEL`, `--accel`, `lumen profile`, and the tier table of A 2.1 and 3.1. No other page changes.
- `benchmarks/capeval/capped.sh`: accept `--tier <lite|standard|workstation|server>` and set `MemoryMax` and `AllowedCPUs` from the envelope (lite: `5800M`, `0-3`, exactly as today). With no flag, behaviour is unchanged.

CLI behaviour:

```
lumen profile                     human table
lumen profile --json              {profile, source, accelerator, effective_class, envelope, base, settings}
lumen --accel none <cmd>          force the CPU path
LUMEN_ACCEL=cuda LUMEN_PROFILE=workstation lumen profile --json
```

A failed GPU call falls back to the CPU path of the same tier, logs the reason once, and returns no error.

Tests (PR 1), all in Rust, no network:

- `tier_effective_class_table`: fixed `Hardware` values give the classes of A 2.2, including unknown VRAM (no promotion), host RAM 8,191 MiB (no promotion) and 8,192 MiB (promotion), and a 64 GiB machine with 4 cores (`standard`).
- `profile_select_unchanged`: `Profile::select` over a table of RAM and core pairs, including unknown RAM, equals the pre-change results (golden table committed in the test).
- `learn_envelope_lite_pinned`: `Profile::Lite.learn_envelope()` equals the golden record; the same for the other three tiers.
- `accel_precedence`: flag over env over config over auto; an invalid `LUMEN_ACCEL` is ignored with a message, like an invalid profile.
- `profile_json_roundtrip`: `lumen profile --json` output parses and carries the keys above (CLI test, in `crates/lumen-cli/tests/`).
- `settings_lists_accel`: `lumen settings` shows `accel` with its source.
- `lite_settings_golden`: `Profile::Lite.settings(&hw)` equals the committed golden for fixed `hw`, for all four tiers (HT0 "Settings").

## 2. PR 2: tier-scaled learning (Python)

**Files:**

- `python/lumen_lab/tier.py` (new): `Tier` record read from `lumen profile --json` (binary found as `learnsim.cli_runner.find_binary` does), or from `LUMEN_PROFILE` and `LUMEN_ACCEL` when no binary is given; adds the CUDA device name and VRAM from `torch`; returns the envelope. No detection of RAM or cores in Python.
- `python/lumen_lab/adapter/tiers.py` (new): the base table (repo, pinned revision, `weights_sha256`, `config.json` hash, layers, hidden, licence status, `fisher_sha256`) read from `benchmarks/tiers/pins.json`, and the candidate lists read from `benchmarks/tiers/candidates.json`. `lite` entries are read from `model.py` and `gate.py` constants and never retyped.
- `python/lumen_lab/adapter/model.py`: generalise `fetch_base` to any base in the table; keep `REPO`, `REVISION`, `WEIGHTS_SHA256` as the `xsmall` entry with unchanged values. `MODES` gains `full`; `RANK` and `ALPHA` become per-candidate with the current values as the `lite` default.
- `python/lumen_lab/adapter/train.py`: device selection (`cuda` only when the tier says so and a probe succeeds, else CPU), fp16 autocast with a gradient scaler on CUDA, gradient checkpointing when the candidate says so, full fine-tuning mode, strict deterministic algorithms with `nondeterministic_ops` recorded, `torch.set_num_threads` from the envelope. The CPU fp32 path must not change arithmetic: the loss, the schedule and the batch order stay as they are.
- `python/lumen_lab/adapter/fisher.py` or the existing Fisher builder, extended to take a base: writes one `lumen-fisher/1` file per base (small, base, large; xsmall's exists) from the ADR 0022 pack. A base without a pinned Fisher file is refused by the trainer. No gated data is read.
- `python/lumen_lab/adapter/select.py` (new): `select_candidate(examples, candidates, folds=3, seed)` runs the tier's candidate list under k-fold cross-validation on the training labels only and returns the chosen candidate with its fold scores. It takes no holdout and no eval data.
- `python/lumen_lab/adapter/export.py`: write the new `backend.json` fields (`trained_on`, `base_id`, `base_sha256`, `mode`, `rank`, `precision`, `fingerprint`, `min_serving_class`, `resident_mb`). Existing fields and existing artefacts stay valid; a record without the new fields is read as `lite`.
- `python/lumen_lab/adapter/fingerprint.py` (new): the tier fingerprint of A 5.3 (SHA-256 of canonical JSON of the listed fields).
- `python/lumen_lab/adapter/gate.py`: `scan_triggers` takes `trigger_tokens` from the tier; the token stream extends the existing seeded draw, so the first 3 tokens are identical to today's for the same `--trigger-seed`. The pass rule (`candidate_flips <= champion_flips`) and every floor are untouched; with more than 3 tokens the rule must hold over the first 3 tokens and over the whole set (both counts are reported), because a pass on the whole set does not imply a pass on the first 3. `gate.py` must not import the tier types (HT5 (a)).
- `python/lumen_lab/adapter/run.py`: new flags below. With no new flag the commands behave as today.
- `python/lumen_lab/learnsim/s7.py` and `learnsim` CLI: a `--tier` option that selects the learner configuration for the S7 arms; with `--tier lite` the output is byte-identical to the recorded S7 run (HT0).
- `crates/lumen-server/src/engine.rs` and `crates/lumen-cli/src/learn.rs`: the serving check of A 6 (base present and licensed, `resident_mb` within the serving budget, latency probe, own G1 and G2) on `lumen learn shadow set` and `promote-adapter`, with the reason codes `base_missing`, `memory`, `latency`, `gate`. `Engine::served_verifier` keeps returning the configured checker when the pinned hash does not match.

**CLI flags (Python):**

```
lumen-lab learn train   --tier auto|lite|standard|workstation|server   (default auto: from `lumen profile --json`)
                        --accel auto|none|cuda                          (default auto)
                        --base xsmall|small|base|large                  (default: the tier's base; must not exceed the tier unless --allow-research)
                        --candidates <file>                             (default: benchmarks/tiers/candidates.json)
                        --folds 3                                       (selection folds when the tier has K > 1)
                        --trigger-tokens N                              (default: the tier's)
                        --report <file>                                 (adds fingerprint, nondeterministic_ops, selection scores)
lumen-lab learn gate    --trigger-tokens N                              (gate adds nothing else; no tier flag)
lumen-lab learnsim s7   --tier lite|standard|workstation|server --out <dir>
lumen-lab tiers smoke   --tier <t> --seed 0 --out <file>                (P3: timing, peak RAM, peak GPU memory; no eval claims)
lumen-lab tiers run     --tier <t> --seeds 0 1 2 3 4 --out <dir>        (HT1, HT3 inputs)
lumen-lab tiers probe   --bases xsmall small base large --tokens 48 --out <file>   (HT4, inference only)
```

A base above the tier is refused with exit code 2 unless `--allow-research` is given. Base and large are cleared (D2), so within the tier they need no flag.

**Tests (PR 2), all CPU, under a minute each, no network, tiny models built in code (a 2-layer config with random weights):**

- `test_lite_unchanged`: `--tier lite` with the shipped training settings gives the same weights SHA-256 and the same loss sequence as the committed reference for the same seed (HT0).
- `test_tier_envelope_pinned`: the `lite` envelope read from `lumen profile --json` equals the constants in `model.py` and `gate.py`.
- `test_base_above_tier_refused`: exit code 2, and no download starts.
- `test_gpu_failure_falls_back`: a simulated CUDA failure reruns on CPU, records the reason and returns the same result as a CPU-only run.
- `test_selection_uses_training_labels_only`: `select_candidate` is called with the holdout ids poisoned; any read of them raises.
- `test_selection_k_candidates_one_gate_call`: K candidates produce exactly one gate report (the multiplicity rule of A 4.2).
- `test_trigger_stream_prefix`: the first 3 tokens of a 12 and a 48 draw equal the 3-token draw for the same seed; a candidate that flips more than the champion on the first 3 tokens fails the 48-token scan even when it flips fewer on the other 45 (the conjunction rule).
- `test_gate_is_tier_blind`: `gate.py` source has no reference to the tier types, and the gate report for a fixed candidate, holdout and seed is identical (minus the tier and fingerprint fields) under all four tiers (HT5 (a)).
- `test_fingerprint_stable`: same inputs give the same fingerprint; any field change gives another; key order does not matter.
- `test_backend_record_old_reads_as_lite`: a `backend.json` without the new fields loads as `lite`.
- `test_serving_refusals`: an artefact with `base_id=base` on a `lite` deployment is refused with `base_missing`, then `memory`, then `latency`; a tampered `onnx_sha256` is refused; after each refusal the served verdicts are byte-identical to before (HT6).
- `test_cpu_two_runs_identical` (P2): two runs, same fingerprint, same weights SHA-256.

## 3. Reproducibility and resource handling

- Seeds: the data order and the candidate seeds derive from the run seed and the candidate index only, never from the tier or the clock. The split of a subset depends on the seed and the data only; every results file records `split_sha256` and `data_sha256`.
- Strict deterministic algorithms are requested on CUDA. Operations without a deterministic kernel are listed in `nondeterministic_ops`.
- Concurrency: the tier's `parallel_jobs` is enforced by a lock file in the data folder (one lock per slot). A job above the limit waits. `lite` has one slot, as today.
- Memory: a job that exceeds its envelope is killed by the cgroup (CPU) or fails with an out-of-memory error (GPU) and is recorded as "does not fit"; it is not retried with smaller settings.

## 4. PR 3: capeval changes to score a second tier

capeval already runs each comparison under the laptop cap and compares the engine to rivals (`docs/eval/capability-plan.md`). It must now also compare the engine at one tier with itself at another, on the same data.

Files:

- `python/lumen_lab/capeval/common.py`: every result record gains `tier`, `accelerator`, `fingerprint`, `split_sha256` and `data_sha256`. A result without them reads as `lite`.
- `python/lumen_lab/capeval/tiers.py` (new): `compare_tiers(a, b, hypothesis)` that refuses to compare two results with different `split_sha256`, `data_sha256` or seed lists (the voided-comparison rule of P), and computes the contrasts of HT1 to HT4 with `capeval/stats.py` (`paired_draws`, `interval`) the seed bootstrap for HT3 and the exact one-sided sign test on claims for HT4. The family level is 0.05 / 3 (Bonferroni), not the Holm levels used for rivals; the module states which it uses.
- `python/lumen_lab/capeval/h2h_adapter.py`: optional `--tier` so the adapter comparison runs the tier's learner; the default stays `lite`, and `lite` output is byte-identical (HT0).
- `python/lumen_lab/capeval/cli.py`: `COMPARISONS` gains `tiers`; `capeval run --job tiers --tiers lite workstation --out <dir>` and `capeval verdict` print a tier table next to the rival tables. `benchmarks/capeval/efficacy.json` gains the rows for HT1 to HT7 with their pass rules copied from P, and the verdict wording rules stay (a hypothesis that fails is reported as failed).
- `python/lumen_lab/capeval/conformance.py`: a conformance check "gates take no tier input" (the source check of HT5 (a)) and "tier layer lite output unchanged" (HT0).
- `.github/workflows/tiers-linux.yml` (new, `workflow_dispatch` with input `commit`, plus a `--smoke` pull-request run on its own paths): jobs `ht0` (HT0 harness, a required status check), `probe` (HT4), `gates` (HT5, HT6, HT7 CPU), and `arms-cpu` (`lite`, `standard` when it fits). All actions pinned to commit SHAs as in the existing workflows; `permissions: contents: read`; secrets only on `workflow_dispatch`.
- `benchmarks/tiers/` (new): `pins.json`, `candidates.json`, `README.md` (how to run and what the files mean), `kaggle.py` (writes the kernel folder and calls `kaggle kernels push`; reuses `benchmarks/train/portable/` if it has merged, otherwise stays a small standalone script; the kernel is private (`is_private: true`), reads `HF_TOKEN` only through Kaggle's secret store, and never writes the token, AggreFact text or rows to its source, outputs or logs; a test greps the kernel folder and a smoke log for the token and for dataset text; D1).
- `benchmarks/results/tiers/` receives the result files. Rows and weights are never written there.

Tests (PR 3):

- `test_compare_tiers_refuses_mismatched_splits`.
- `test_compare_tiers_family_level`: the Bonferroni level and the percentile bounds are 0.0167 and 98.33%.
- `test_lite_default_in_capeval`: with no tier flag, every existing capeval output is byte-identical.
- `test_ht3_infinite_rule`: a sampler that never reaches the target counts as infinite in `L*` ratios.
- `test_ht4_sign_test`: the exact one-sided claim-level sign test on a hand-computed table of per-claim differences (HT4).
- `test_ht3_seed_bootstrap`: the 98.33rd percentile rule, with the ratio 0 and infinity cases of the prereg.

## 5. HT0 harness

One test module per language plus one script, all green in PR 1 and re-run by every later tier track:

- Rust golden tests of section 1 (settings, detection, envelope).
- `python/tests/test_ht0.py`: loads the reference list `benchmarks/tiers/lite-reference.json` (committed in PR 1: the SHA-256 of each deterministic output at the reference commit, with the timing and memory field names to strip) and checks the current outputs against it for each feature the PR touches. A track adds its own entries when it starts, from its own merge base, never edited afterwards.
- A CI step that runs the suite under `LUMEN_PROFILE=lite` and under `LUMEN_PROFILE=lite` with the `lite` envelope on a larger runner image (the forced case). The reference file `benchmarks/tiers/lite-reference.json` is append-only: a CI step fails on any changed or removed line after its first commit. Larger runners are a paid product and are not used; the forced case runs the standard runner under the `lite` envelope.

## 6. Running the evaluation

Follow P. In order:

1. P0: write `benchmarks/tiers/pins.json` (repository, revision, weights SHA-256 and `config.json` hash of the xsmall, small, base and large `cross-encoder/nli-deberta-v3-*` models, with their layer and hidden sizes (read on 2026-12-17: 12x384, 6x768, 12x768, 24x1,024; re-confirm from the pinned revisions), the SHA-256 of each base's Fisher file, and the HT4 token seed) and `candidates.json`; commit; then a dated addendum to P quoting both SHA-256 values. Re-read H2, H3, H8 and C15 reference numbers from the committed result files and record file and commit.
2. P1 and P2: the HT0 harness and the CPU determinism test, green at the merge commit. P1 also re-runs the `lite` S7 arm with the new harness (it writes `split_sha256` and `data_sha256`) and checks that it reproduces the recorded H2 numbers (69.11, 58.75, 56.13); the recorded S7 files are not used as an arm.
3. P3: `lumen-lab tiers smoke` for each arm (CPU on CI, GPU on Kaggle T4). Fix the cost cap from its timing. Record peak memory (PM-T1, PM-T2, PM-T3, PM-T4).
4. P4: D1 is decided (yes). Before the first GPU arm the owner must have put the token in Kaggle's secret store; if it is not there, run the CPU parts only and report the GPU hypotheses as "waiting for the token".
5. Recorded runs, each once: `tiers-linux` for the CPU parts; Kaggle T4 for `workstation` and `server` (then Modal, Lightning, Colab if the weekly quota is spent). Use only hours the multi-cloud plan marks spare. Each GPU headline run is repeated once for HT7.
6. Write the results files, then the summary table of P. Add a `docs/claims-ledger.md` row only for what a results file backs. Update the open-items file for D1, D2 and D3 (all decided; H8-L3 is deferred behind the HT1 result, per the prereg).

## 7. Done when

- PR 1, 2 and 3 are merged with CI green; no test was removed or loosened; HT0 passes for every touched feature.
- The CPU parts of the preregistered evaluation are run and reported, whatever the outcome.
- The GPU parts are run, or each is recorded as blocked with its blocker named (the token, spare GPU hours, an out-of-memory result).
- Docs match what was built: the design addendum, the configuration page, the capeval plan and the claims ledger.
- No token, dataset row or weight is in the diff or in any log committed.
