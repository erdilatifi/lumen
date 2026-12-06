# Phase 8: Certification workflow and the reference run

Roadmap: Phase 8, §3.4 (label noise), §3.6 (reference run), T9. Prior work: `lumen-stats` (Phase 6, `docs/devlog/M35.md`), the cascade and the calibration read (Phase 7, `docs/devlog/M36.md`).

## 1. Problem

`lumen-stats` can turn labelled answers and labelled controls into a certificate, but nothing produces those labels. A user cannot sample their own answers, label them blind, measure how often the labellers miss errors, or bind the result to the verifier that will enforce it. `lumen verify` and `lumen serve` ignore certificates. The reference run that shows the mechanics on public human labels (T9) has not been made, and nothing stops a later change from silently moving verdicts on the splits the reference run rests on.

## 2. Requirements

- R1. `lumen certify sample` draws answers uniformly without replacement, from the stored traces of a collection (path D) or from a `lumen-record/1` log (`--from-log`). `lumen serve --record <file>` writes that log locally, only when set.
- R2. `lumen certify build` mixes the sampled answers with controls in two tiers: `synthetic` (one released sentence changed by a number swap or a negation) and `natural` (sentences known to be unsupported from a human-labelled file). The control share is drawn at random in [10%, 20%] from the run seed and never exceeds 20%.
- R3. The labelling view is blind: no verdict, score, tier or control marker reaches the reviewer. Each reviewer sees the items in their own shuffled order. Keyboard first.
- R4. Two reviewers label independently. A sentence is unsupported when either flags it (union of two). Flags are final: the merge never removes one.
- R5. `lumen certify issue` writes `certificate.json`: the preset, the threshold or the verdict "not certifiable", m_u with its binding tier and its assumption, the sensitivity table, the counts, and the binding to the verifier configuration by SHA-256. "Not certifiable" states the smallest α that the same data would certify, or that none would.
- R6. `lumen verify --certificate` and `lumen serve --certificate` enforce the certificate: a stale binding is refused, a not-certifiable certificate is refused with its certifiable α, a valid one releases only sentences at or above the threshold.
- R7. A simulation with reviewers whose miss rates are known runs the whole workflow and shows the corrected bound holds: the rate of wrong certificates is at or below δ.
- R8. The reference run: the threshold is frozen from the calibration Learn-then-Test result, pre-registered, and the lock split is read once, through the existing guard, at milestone `phase-8-reference-run`. Ledger rows are added whatever the outcome.
- R9. A verdict-regression check over the fit and calibration splits fails on any difference from the frozen run.
- R10. Labelling speed is measured with the assistant driving the view (label type: constructed).

Non-goals: the proxy (Phase 10), anytime monitoring in production (Phase 9), real human labelling (owner list), any change to the verifier or its thresholds.

## 3. Current architecture

- `lumen-stats`: `certify(plan, grid, answers, tiers)` returns a `Certificate` with `Verdict::{Certified, NotCertifiable{certifiable_alpha}}`, `MissBound` (per-tier Clopper-Pearson at δ/4, at least 60 controls per tier, control share ≤ 0.2), the fixed-sequence steps and the sensitivity table at assumed m_u ∈ {0, 5%, 10%, 20%}.
- `lumen-verify`: `Report` with `VerifierInfo{name, backend_sha256, calibration, mode, uncertain_margin, assurance, escalation}`; assurances `standard`, `exact`, `high`.
- `lumen-cli`: `verify` over a JSONL of requests; `stats ltt`.
- `lumen-server`: Axum, RFC 7807 errors, SQLite `traces` with `collection_id`, `query`, `answer`, `sources`, `claims`.
- Lab: `reference.py` (split guard, hash-chained reads log, `export`), `cascade.py` (support and release rules, LTT tables).
- Web: TanStack router with lazy screens; monochrome instrument-panel look.

## 4. Proposed design

### 4.1 Support and release

One definition shared by the certificate, enforcement and the lab, the same as `benchmarks/cascade/config.json`:

- Sentence support = score when the verdict is `supported` or `uncertain`, score − 1 otherwise, clamped at 0. `not_checkable` sentences have no support and are never released.
- At threshold τ, a sentence is released when its support ≥ τ. An answer is released when at least one sentence is released. An error is a released sentence that the union labels unsupported.

### 4.2 Run directory

`lumen certify` works in one directory:

- `run.json`: `lumen-certify-run/1`, preset, seed, control share, source (collection or log path and its SHA-256), the binding (§4.5), item counts.
- `requests.jsonl`: the sampled answers as `lumen-verify/1` requests; `reports.jsonl`: their reports, from `lumen verify`.
- `items.jsonl`: the blind items. Each holds an opaque item id, the question, the passages and the sentence texts. Nothing else.
- `key.json`: per item, answer or control; for answers the sentence supports; for controls the tier and the planted sentence index. Never served.
- `labels/<reviewer>.json`: flagged sentence indexes per item, the items finished, seconds per item.
- `certificate.json`.

### 4.3 Sampling

- Path D reads the stored traces of the collection; `--from-log` reads `lumen-record/1` lines `{id, at, request, report}`. Both become `lumen-verify/1` requests.
- `fastrand` with the run seed draws `--answers N` without replacement. The default N is the plan's sample size at an assumed release share of 0.5, no planned errors and m_u = 0.05. Fewer candidates than N is an error that names both numbers.
- A second, disjoint draw of up to N unsampled answers is the donor pool for synthetic controls; it never enters the certificate's answers.

### 4.4 Controls and blinding

- Share s is drawn uniformly in [0.10, 0.20] from the seed. Controls = floor(s × (answers + controls)), split evenly between tiers; a tier with no source gets none.
- Synthetic: from a donor answer, take one sentence the verifier would release at the loosest grid point, change one number (n → n + 1, or a different number word) or insert or remove a negation (`not`, `never`), and keep the other sentences unchanged. A donor with no such sentence is skipped.
- Natural: `sample --natural <file>` lines `{question, passages, sentences, unsupported: [i]}` from adjudicated or public human labels. They are added to `requests.jsonl` and verified with the answers; `build` keeps one only when its planted sentence would be released at the loosest grid point.
- Items get ids from a keyed hash of the seed and position, and are written in a shuffled order. The reviewer order is a second shuffle keyed by the reviewer name.
- Controls for the same reviewer pair accumulate: `issue --prior <run-dir>` adds earlier runs' control batches when their reviewer names match, one batch per run.

### 4.5 Binding

`binding = {format: "lumen-certificate-binding/1", verifier, backend_sha256, calibration, mode, uncertain_margin, assurance, escalation: {backend, backend_sha256, band} | null}` taken from `VerifierInfo`. `binding_sha256` is the SHA-256 of its canonical JSON (keys sorted, no spaces). `build` takes it from the first report; reports that disagree are an error.

### 4.6 Union of two and issuing

- `issue` needs exactly two reviewers with every item finished, else it lists who is missing what.
- An answer sentence is unsupported when either reviewer flagged it. A control is missed when neither flagged its planted sentence; a flag elsewhere in a control does not count as a catch. Disagreements are written to `disagreements.jsonl` for the record; they change nothing.
- Answers and control tiers go to `lumen_stats::certify` with the preset and the grid 1.00 → 0.05 by 0.05. Below 60 controls in any tier with a source the error says how many more are needed.
- `certificate.json`: `lumen-certificate/1`, the binding and its SHA-256, the preset (α, δ), the verdict with τ or the certifiable α, the released share, m_u with its binding tier and per-tier bounds, the assumption ("reviewer misses on controls are as frequent as misses on real errors"), the sensitivity table, the counts (answers, released, errors, controls per tier, missed), the reviewers, the run SHA-256 (of `items.jsonl` and `key.json`), `issued_at`.
- `lumen certify status` prints progress per reviewer and, once both are done, what `issue` would print.

### 4.7 Enforcement

- `lumen verify --certificate <file>` and `lumen serve --certificate <file>` load it once. The binding of the running verifier is computed before any request from the pinned backend specs (names and pinned ONNX SHA-256), so a lazily loaded escalation backend need not be loaded; a mismatch stops the command (CLI exit 5 `CERTIFICATE_REFUSED`, server refuses to start) with both SHA-256 values and the fields that differ.
- A not-certifiable certificate stops the command with "not certifiable at α = …; the same data certifies α = …" (or "no α ≤ 0.5").
- With a certified one, each report gains `certificate: {sha256, preset, alpha, delta, threshold, released}`; `verified_text` holds only released sentences, and is empty when the answer is not released. Verdicts and scores are unchanged.
- A per-request assurance that differs from the bound one is refused: CLI exit 5, server 409 `verify/certificate-stale` (RFC 7807).

### 4.8 Labelling view

- Server: `serve --certify <run-dir>` mounts `GET /v1/certify/items?reviewer=<name>` (blind items in that reviewer's order and that reviewer's own saved labels; no route returns another reviewer's labels) and `PUT /v1/certify/labels/<reviewer>` (whole label file, atomic write). Without `--certify` both answer 404 `certify/no-run`. The reviewer name is `[a-z0-9-]{1,32}`.
- Web: route `/certify`. The reviewer types a name once. One item at a time: question, passages, numbered sentences.
- Keys: `j`/`k` move between sentences, `f` toggles a flag, `n` or Enter saves and goes to the next item, `p` goes back, `?` shows the keys. A counter shows items done and left; seconds per item are recorded.
- No verdict, score or control marker exists in the payload, so none can leak through the view.

### 4.9 Simulation

- `crates/lumen-certify/tests/simulation.rs` and `examples/simulate.rs`. A population where the true answer error rate at every threshold is above α (the null: any certificate is wrong). Two reviewers miss each real error and each planted control independently with known rates m₁, m₂.
- Each run goes through sample → build → simulated labels → issue on in-memory files. Wrong-certificate rate over R runs, with a Clopper-Pearson 99.9% upper bound, must be ≤ δ. Settings: (m₁, m₂) ∈ {(0, 0), (0.1, 0.1), (0.3, 0.2)} at `certified`. The test runs a small R; the example writes `benchmarks/certify-sim/results.md` with R = 2,000.

### 4.10 Reference run (T9)

- T9 on this data is at `certified` (α = δ = 5%), as fixed in `docs/prereg/2026-11-23-ragtruth-reference.md`. The `high` bound (δ = 1%) is reported beside it as descriptive.
- Frozen threshold rule: τ is the last threshold the calibration fixed sequence passed at `certified`, m_u = 0, on the cascade path. When none passed, τ is the first grid point, 1.00, where the sequence stopped. From `benchmarks/cascade/report.md` this gives τ = 1.00.
- Population: the 360 lock primary answers from the frozen manifest. One hypothesis is tested at a τ chosen without lock data, so the full δ applies; δ/2 belongs to the fixed sequence on calibration only.
- No controls exist for RAGTruth, so m_u is not measured. The read reports the Clopper-Pearson upper bound at δ on the released lock answers at τ, against α(1 − m_u) for assumed m_u ∈ {0, 5%, 10%}, and the certifiable α = upper / (1 − m_u).
- Order: write and commit `docs/prereg/2026-11-29-reference-run.md` with one line each for `config_sha256`, `threshold`, `calibration_read`, `milestone` (the `high` bound uses the same τ); export lock through `reference-export --milestone phase-8-reference-run`; run the cascade on the lock primary answers; `lumen-lab t9` computes the single result into `benchmarks/reference/t9.json` and `t9.md`. Not certifiable counts as a T9 miss and is expected.
- The lock files are never opened by hand, and nothing is rerun on them.

### 4.11 Verdict regression

- `benchmarks/reference/verdicts.json`: per split (fit, calibration), the binding SHA-256 and per primary answer the SHA-256 of its sentence verdicts and scores as reported (3 decimals).
- Fit primary answers are exported freely and run once through the cascade; calibration uses the Phase 7 requests and reports already on disk. No split is re-exported, and no labels are read.
- `lumen-lab verdict-check --lumen <exe>` reruns `lumen verify` on both request files and fails with the first differing answer ids. `--freeze` writes the file and is used once here. A change that moves verdicts must regenerate the file and mark the reference run stale in the ledger in the same commit (roadmap §T9).

## 5. Files

- New crate `crates/lumen-certify`: `lib.rs`, `run.rs` (directory, formats), `sample.rs`, `controls.rs`, `binding.rs`, `issue.rs`; tests `workflow.rs`, `simulation.rs`; `examples/simulate.rs`.
- `crates/lumen-cli`: `certify.rs`, `main.rs` (subcommand, `verify --certificate`, `serve --certificate --certify --record`), `verify.rs`.
- `crates/lumen-verify`: `format.rs` (`CertificateInfo` on `Report`), release rule.
- `crates/lumen-server`: certify routes, record writer, enforcement, OpenAPI.
- `web/src/screens/certify.tsx`, router entry, API types, tests.
- `python/lumen_lab/reference.py` or a new `t9.py` (`t9`, `verdict-check`), tests.
- `docs/prereg/2026-11-29-reference-run.md`, `benchmarks/reference/{t9.json,t9.md,verdicts.json}`, `benchmarks/certify-sim/`, book pages, `CHANGELOG.md`, `docs/claims-ledger.md`, `docs/devlog/M37.md`.

## 6. Edge cases and errors

- Fewer candidates than N; empty collection; log lines that fail to parse (error with line number).
- Reports whose binding differs from the first; reports missing for a sampled request.
- A reviewer label file with an unknown item id or a sentence index out of range: rejected on PUT and on issue.
- Same reviewer name twice; three reviewers; a reviewer with items left.
- A tier with fewer than 60 controls; the share cap of 20% when a tier has no source.
- A certificate file with an unknown format or a hand-edited body: the stored `certificate_sha256` over the rest must match.
- `--certificate` with `--assurance exact` or another assurance than the bound one.

## 7. Compatibility

`Report.certificate` is optional and absent without `--certificate`; `lumen-verify/1` readers ignore it. No migration. Existing CLI flags keep their meaning. The local_only, no_llm and zero-request tests stay as they are; `certify` and the labelling routes make no network request.

## 8. Testing strategy

- Unit: support and release, sampling without replacement and determinism by seed, share in range and capped, synthetic edits change exactly one sentence, blind items carry no key fields, union-of-two, binding canonical JSON, certificate hash.
- Workflow test: a run directory end to end with fake reports and scripted reviewers.
- Simulation (§4.9).
- CLI: `verify --certificate` refuses stale and not-certifiable certificates and releases at τ.
- Server: routes 404 without a run, PUT validation, blindness of the payload, 409 on a stale assurance.
- Web: keyboard handling and blindness of the rendered view (vitest).
- Lab: `t9` arithmetic on a fixture; `verdict-check` fails on one changed verdict.

## 9. Risks

- A synthetic edit is not re-scored; the control starts from a sentence released before the edit.
- Synthetic controls are easier to spot than real errors; m_u would then be too small. Mitigation: the natural tier, the larger tier binds, the assumption is written in the certificate.
- The verdict check depends on bit-stable ONNX scores on one machine. Rounding to the report's 3 decimals reduces this; a different machine is an owner item.
- The lock cascade run takes about 45 minutes and 1 GB; it runs in the background with nothing else loaded.

## 10. Alternatives considered

- A third reviewer to adjudicate disagreements: rejected; adjudication can only remove flags and the roadmap makes flags final.
- Controls as single sentences inside real answers: rejected; it would change the answers being certified.
- Checking the binding after each report rather than at load: rejected; it would run the model before refusing.

## 11. Acceptance criteria

- A1. The workflow runs end to end (sample, build, two reviewers, issue, enforce) in a test.
- A2. The simulation's wrong-certificate rate is at or below δ in every setting (99.9% upper bound).
- A3. The lock read is logged once in the reads log and T9 rows are in the ledger, met or missed.
- A4. Labelling speed with the assistant driving the view is measured and labelled constructed.
- A5. `lumen-lab verdict-check` passes on the frozen run and fails on a changed verdict.
