# Phase 7: Cascade and the `high` preset

- Roadmap: Phase 7 (`docs/strategy/roadmap.md`, Phase 7, T5, §3.6). Review: `phase-07-cascade-high-review.md`.
- Depends on: Phase 5 bake-off (M34), Phase 6 `lumen-stats` (M35), Phase 3 reference splits.

## 1. Problem

The default verifier is `nli-deberta-v3-xsmall` (fit AUROC 0.720). `nli-deberta-v3-small` is better (0.745) but 1.7× slower at p50. The larger backends were refused export on this machine (M34). No path lets a hard sentence reach the stronger model while easy sentences stay cheap, and nothing stops a backend that does not fit in RAM from being loaded and swapping the laptop to death. The `high` preset in §3.6 has no implementation.

## 2. Requirements

1. Two-backend cascade: the small backend scores every checkable sentence; a sentence whose small-backend score lies in the band `[low, high)` is re-judged by the large backend, and the large backend's judgement replaces the small one.
2. The band is chosen on the fit split by a rule fixed in this spec. T5 is reported on the calibration split.
3. LTT over the threshold pair on the calibration split, with `lumen_stats::ltt::fixed_sequence`.
4. The large backend loads lazily: only when a sentence first falls in the band.
5. A memory guard refuses to load a backend that does not fit, with a typed error. No silent fallback.
6. `--assurance high` on the CLI and `options.assurance: "high"` on `POST /v1/verify`, on `server` and on `lite` when the guard admits it.
7. Every number keeps its label type and lands in `docs/claims-ledger.md`.

Non-goals: certificates (`lumen certify` is Phase 8), a third backend, learned routing, GPU.

## 3. Current architecture

- `lumen_verify::check::Checker { verifier, backend_sha256, margin, batched, typed, glossary }`. `check()` collects pairs with `Recorder`, scores them in one batch with `Prefetched`, judges every sentence, applies typed contradictions, and sets each verdict from `thresholds(id, tuning)` and `margin::for_backend`.
- `lumen_models::registry::open_verifier(id, root)` loads ONNX weights; `Hardware::detect()` reports `available_ram_mb`.
- `request.rs` accepts `options.assurance` ∈ {`standard`, `exact`}. CLI `--assurance` has the same values.
- `lumen-stats` has `ltt::fixed_sequence(grid, answers, target, delta)`; nothing outside the crate calls it yet. It has no serde dependency.
- The reference manifest: calibration 2,166 answers in 360 groups, 360 primary answers. A calibration read is logged, needs a committed pre-registration with `config_sha256` and `grid`, and happens once. The Phase 8 lock read must cite that calibration read's `output_sha256` and the same `config_sha256`.

## 4. Proposed design

### 4.1 Cascade rule

- Score: the large backend's raw sentence score replaces the small one inside the band. The fit analysis showed averaging the two scores is worse than replacing in every band tried (exploratory), so averaging is not offered.
- Verdict for an escalated sentence: the large backend's thresholds and margin. A non-escalated sentence keeps the small backend's. Each `SentenceReport` of an escalated sentence carries `backend`.
- Sentences that are not checkable (`not_checkable`, `unsupported_language`, skipped) are never escalated.
- Typed contradictions run after escalation on the final checks, so they see the score that is shown.

### 4.2 Band selection (fit split, stated before it runs)

- Candidates: `low ∈ {0.05, 0.10, 0.20, 0.30}`, `high ∈ {0.90, 0.95, 0.98, 0.99}`, 16 bands.
- Inputs: the M34 fit reports of both backends (`python/runs/bakeoff/`), sentence AUROC on checkable sentences, label = overlap with an unsupported span.
- Rule: keep bands whose fit AUROC ≥ large AUROC − 0.01; choose the smallest escalated share; ties go to the lower `low`, then the lower `high`. If none qualifies, the band is `[0, 1.01)` (always escalate) and the latency part of T5 is reported as it comes out.
- The 0.01 slack, half of T5's 0.02, leaves room for fit-to-calibration shift. The choice is exploratory, label type `external human-labelled`, and is written to `benchmarks/cascade/band.json`.
- The band is a routing parameter, like the bake-off's choice of default backend, which the Phase 3 pre-registration allows on fit. It does not decide what is shown: verdict thresholds stay the Phase 2 registry values. Shipping it in the default config is listed as an owner item next to the MS MARCO terms decision.

### 4.3 Configuration

- `VerifyConfig.cascade: Option<CascadeConfig>`, `CascadeConfig { model: String, low: f32, high: f32 }`, `#[serde(default)]`. Default `None`.
- `CascadeConfig::default()` holds the band from §4.2 and `nli-deberta-v3-small`. `--assurance high` without a pipeline cascade uses the default.
- Validation: `0 ≤ low < high ≤ 1.01`, `model` differs from `verify.model`. Invalid → config error at load.

### 4.4 `lumen-verify` changes

- `pub struct Escalation { pub verifier: Arc<dyn LazyVerifier>, pub low: f32, pub high: f32 }`, where `LazyVerifier` is a small trait in `lumen-verify`: `fn id(&self) -> &str` and `fn get(&self) -> Result<(Arc<dyn Verifier>, Option<String>)>`. `lumen-verify` stays free of model loading; the CLI and server supply the loader.
- `Checker.escalation: Option<Escalation>`. After the first pass, the indices whose rounded score (the report's `round`) is in band are collected, so the lab and the runtime route identically. If none, the large backend is never loaded. Otherwise `get()` loads it once (cached by the implementer), and only the escalated sentences are re-judged through their own `Recorder`/`Prefetched` pass, cloned with their original indices and written back by index.
- `VerifierInfo.escalation: Option<EscalationInfo { backend, backend_sha256, low, high, escalated }>`, skipped when `None`; `escalated` counts sentences.
- `SentenceReport.backend: Option<String>`, skipped when `None`.
- `assurance: "high"` is accepted by `request.rs`. It is valid with `answer_sentences` (unlike `exact`). The report's `verifier.assurance` is `"high"`. Without a certificate the report stays uncertified, as `standard` does; §3.6 thresholds arrive with Phase 8.
- A `high` request on a checker without escalation is a request error (`assurance "high" needs a cascade`), never a silent downgrade.

### 4.5 Memory guard (`lumen-models`)

- `pub fn fits(weights: &Path, hardware: &Hardware) -> Result<(), ModelsError>`.
- Need = 4 × `model.onnx` size + 128 MB working set + 256 MB headroom. Refuse when `available_ram_mb` < need, with `ModelsError::DoesNotFit { backend, need_mb, available_mb }`.
- The factor 4 is the M34 measurement rounded up: small peaked at 0.69 GB for 173 MB of weights (4.0×), xsmall 0.47 GB for 91 MB (5.2× including the runtime). The fixed 128 MB covers the runtime; the factor is applied to weights only. Measured, then rounded up, not assumed.
- The guard runs at load time on current free memory, so the already-resident small backend is accounted for. It runs before every lazy load of an escalation backend, and in `lumen pull`/`doctor` paths it is advisory only (not changed in this phase).
- CLI: exit code 4 (`DOES_NOT_FIT`) with the numbers. Server: RFC 7807 503 `verify/does-not-fit` with `need_mb` and `available_mb` in the detail. `high` never falls back to the small backend alone.

### 4.6 Lazy loading

- CLI: `LazyOnnx { id, root, cell: OnceLock<Result<…>> }`, built in `verify.rs`, loads on first `get()`, runs the guard first.
- Server: `Engine::strict_verifier` already caches by id. A `LazyEngine` adapter calls it through `Handle::block_on` inside `spawn_blocking`, after the guard.
- A request with no sentence in band loads nothing; a test asserts the loader is not called.

### 4.7 LTT over the threshold pair

- The pair is `(a, b)`: threshold `a` for sentences scored by the small backend, `b` for escalated ones.
- The path through the pair is fixed before calibration is read: the diagonal `a = b = t`, `t` over `GRID = 1.00, 0.95, …, 0.05` (strictest first, §3.6). On the diagonal the pair reduces to one support value per sentence, so `fixed_sequence` applies unchanged.
- Support follows the Phase 3 rule on the cascade report: score for `supported`/`uncertain`, score − 1 otherwise, not-checkable sentences excluded; values below 0 are clamped to 0 for the crate (they never release at `t ≥ 0.05`, so tallies are unchanged).
- Only primary answers enter LTT (360).
- Run at `high` (α = 1%, δ = 1%) and `certified` (α = 5%, δ = 5%), each at δ/2 per §3.6, against α(1 − m_u) for m_u ∈ {0, 0.05, 0.10}. `high` needs ≥ 528 released answers with zero errors; 360 primary answers cannot reach it. That is reported as "not certifiable at `high` on this split", not hidden.
- The same read also runs LTT on the xsmall-only reports, as a descriptive table. The pre-registration binds the cascade path for the Phase 8 lock read; the xsmall-only table is not eligible for it.

### 4.8 `lumen stats ltt` bridge

- `lumen stats ltt <answers.jsonl> --target <α> --delta <δ> [--grid 1.0,0.95,…]`. Each line: `{"sentences":[{"support":f,"flagged":b}]}`. Prints `{"steps":[{threshold,released,errors,upper,passed}],"chosen":threshold|null}`.
- `lumen-cli` gains `lumen-stats` as a dependency; JSON mapping lives in the CLI, so the crate stays serde-free.

### 4.9 Calibration read and T5 report

- Pre-registration `docs/prereg/2026-11-29-cascade-calibration.md`, committed before the read, with `config_sha256` = SHA-256 of `benchmarks/cascade/config.json` (both backend weight hashes, band, path, grid, presets, m_u, support rule) and `grid`.
- `lumen-lab reference-export --split calibration` once; the primary 360 requests are kept (`cascade-requests`).
- Three runs in sequence, in the background: xsmall, small, cascade (`benchmarks/cascade/run.ps1`), each recording p50/p95 and peak RAM as M34 did.
- `lumen-lab cascade-report` computes on calibration, over the checkable sentences of the 360 primary answers: sentence AUROC with cluster bootstrap (2,000, seed 7) for the three runs, cascade − large AUROC difference with a paired cluster interval, escalated share, p50 ratio cascade/small-backend, LTT tables, and the T5 verdict:
  - latency met if cascade p50 ≤ 3 × xsmall p50;
  - accuracy met if cascade AUROC ≥ small AUROC − 0.02 (point estimate; the interval is reported beside it).
- The large backend's load time is read from the run's timing and reported apart; p50 includes it on one answer only.
- Label type: `external human-labelled`, calibration split, primary answers. The band was chosen on fit, so the T5 numbers are confirmatory for this design; anything computed after looking at calibration is labelled exploratory.

## 5. Files

- `crates/lumen-core/src/config.rs`: `CascadeConfig`.
- `crates/lumen-verify/src/{check.rs, format.rs, request.rs, escalate.rs}`: cascade.
- `crates/lumen-models/src/{guard.rs, error.rs, lib.rs}`: memory guard.
- `crates/lumen-cli/src/{main.rs, verify.rs, stats.rs}`, `Cargo.toml`: `--assurance high`, lazy loader, `stats ltt`.
- `crates/lumen-server/src/api/verify.rs`, `engine.rs`: `high`, 503 problem.
- `python/lumen_lab/cascade.py`, `cli.py`, `tests/test_cascade.py`.
- `benchmarks/cascade/{config.json, band.json, run.ps1, results.json}`.
- Docs: `docs/prereg/2026-11-29-cascade-calibration.md`, `docs/claims-ledger.md`, `docs/book` verify page, `CHANGELOG.md`, `docs/devlog/M36.md`.

## 6. Edge cases and errors

- No sentence in band → no load, `escalation.escalated = 0`, report otherwise identical to the small backend's.
- The large backend fails to load or does not fit → the whole request fails (CLI exit 3 or 4; server 503). Never partial.
- `answer_sentences` with `high` → allowed; escalation applies per given sentence.
- `exact` and `high` are exclusive values of one field.
- Large backend id equal to small → config error.
- `stats ltt`: empty file, support outside [0, 1], or a non-decreasing grid → the crate's `StatsError`, exit 2.

## 7. Compatibility

- Reports without escalation serialise exactly as before (new fields skipped when `None`). `lumen-verify/0.1` schema gains an optional `assurance` value and two optional fields; old clients ignore them.
- local_only, no_llm and zero-request tests are untouched: the cascade makes no network call.

## 8. Testing strategy

- `lumen-verify`: a stub small verifier returning fixed scores and a counting lazy large verifier. Tests: in-band sentences are replaced and carry `backend`; out-of-band ones are not; no in-band sentence → loader never called; loader error → request error; verdict uses the large backend's thresholds; typed contradictions see the final score; `high` without escalation is rejected; report without escalation is byte-identical to before.
- `request.rs`: `high` accepted, with and without `answer_sentences`; unknown value message lists `high`.
- `lumen-models`: guard admits and refuses at the boundary; error carries numbers.
- `lumen-cli`: `stats ltt` on a small file matches a hand-computed sequence; exit codes.
- Server: `high` with a stub loader that refuses returns 503 `verify/does-not-fit`.
- Python: band rule on a synthetic table (qualifying and fallback cases, ties); support mapping and clamping; T5 verdict logic; primary filtering; config hash stability.

## 9. Risks

- Calibration shift could push the cascade below small − 0.02 although fit passed. Mitigation: 0.01 slack; the result is reported either way.
- The large model's load time lands on the first escalating request. Reported separately from per-answer p50.
- Peak RAM is xsmall + small ≈ 1.2 GB on `lite`; the guard decides on the actual free memory.

## 10. Alternatives considered

- Averaging scores in band: worse on fit in every band (exploratory). Rejected.
- Escalating whole answers instead of sentences: costs the large model on every sentence of a hard answer. Rejected for latency.
- A 2-D LTT over the full pair grid: needs a multiplicity-correct ordering of 400 cells and more labels. The diagonal path keeps fixed-sequence validity with no penalty.
- Choosing the band on calibration: forbidden by the roadmap's data rule for T5.

## 11. Acceptance criteria

1. `lumen verify --assurance high` and `POST /v1/verify` with `"high"` run the cascade and report escalations.
2. The guard refuses an oversized backend with a typed error on CLI and server.
3. The band comes from the §4.2 rule on fit; the T5 verdict and LTT tables come from one logged calibration read; both are in the ledger with label types.
4. fmt, clippy `-D warnings`, tests for touched crates and the lab pass; smoke on 7720 passes.
