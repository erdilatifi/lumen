# Phase 9: Monitoring

Roadmap: Phase 9, §3.4 (label noise), T4; owner task 3 for the live part. Prior work: the e-process in `lumen-stats` (Phase 6, `docs/devlog/M35.md`), the certification workflow and `certificate.json` (Phase 8, `docs/devlog/M37.md`).

## 1. Problem

A certificate is a statement about the answers sampled before it was issued. Once it is issued, nothing watches the answers that follow. The corpus changes, the questions drift, a parser update moves chunk boundaries, and the released error rate can rise past α while `verify` and `serve` keep releasing at the certified threshold. Phase 6 shipped an e-process, but nothing feeds it labels, nothing acts on its alarm, and nothing reports whether a deployment is being watched at all.

## 2. Requirements

- R1. A sampled label stream: small batches drawn from `serve --record` logs after the certificate, labelled blind by two reviewers with the Phase 8 workflow, turned into one observation per released answer.
- R2. The user states a label rate r (labels per day). The monitor states the labels it needs to detect the design shift and the delay that follows, about 100 / r days at `certified`.
- R3. An e-process alarm that tests the same quantity the certificate bounded: the flagged rate of released answers against α(1 − m_u), with m_u taken from the certificate.
- R4. `lumen certify status` reports `unmonitored`, `healthy` or `alarm`. Without a monitor, without labels, or with a stream older than the stated delay, the state is `unmonitored`, never `healthy`.
- R5. `--on-alarm abstain|exact|annotate` on `verify` and `serve`. The default is `abstain`, and a notice says so when the flag is not given.
- R6. Monitor gauges on `/metrics`.
- R7. T4 in simulation (constructed): the monitor detects a shift from 5% to 15% within 100 labels in at least 90% of runs, and its false-alarm rate is at most δ.

Non-goals: the live ingestion-change check (owner task 3, needs human labels), re-certification after an alarm (a new Phase 8 run), any change to the verifier, the certificate or its thresholds.

## 3. Current architecture

- `lumen-stats::EProcess`: a plug-in Kelly bet against a null mean, alarm when log-wealth reaches ln(1/δ) (Ville). Phase 6 measured 0.09% false alarms at p = α and a median of 338 labels at p = 2α. Its bet starts at zero and learns the mean, so it is slow on short streams.
- `lumen-stats::certify` targets α(1 − m_u) on the flagged rate of released answers: an answer is released when one of its sentences has support at or above the threshold, and it is an error when a released sentence is flagged.
- `lumen-certify`: run directories (`run.json`, `items.jsonl`, `key.json`, `labels/<reviewer>.json`), union of two, `certificate.json` (`lumen-certificate/1`, self-digest `certificate_sha256`, `miss.upper` = m_u), `Enforcer::apply` on a `Report`.
- `lumen-cli`: `certify sample|build|issue|status`; `verify --certificate`.
- `lumen-server`: `serve --certificate --certify --record`; `/metrics` renders counters plus extra gauges from the route.

## 4. Proposed design

### 4.1 What is tested

Let θ₀ = α(1 − m_u), the certificate's own `target`. Each stream observation is x ∈ {0, 1}: 1 when a released answer has a released sentence flagged by either reviewer. The null is that, given the past, P(x = 1) ≤ θ₀. This is the m_u correction the certificate uses: when the joint miss rate of the reviewers is at most m_u and the true error rate is at most α, the flagged rate is at most θ₀. Flags are final, so false flags only raise x; misses only lower it.

Like the certificate, the correction is conservative: when the reviewers miss less than m_u, a stream whose true error rate is exactly α has a flagged rate above θ₀ and can alarm. This is stated in the status output and the docs.

The design alternative is q₁ = 3θ₀, the flagged rate of a stream at 3α (5% to 15% at `certified`) with misses at m_u.

### 4.2 The e-process and its threshold

The monitor bets a fixed fraction λ: W_n = ∏ (1 + λ(x_i − θ₀)), with 0 < λ < 1/θ₀. W is a nonnegative supermartingale under the null, so it is an e-process and its value is reported as the e-value.

The alarm fires when ln W_n ≥ c. Ville's c = ln(1/δ) is valid but loose for a fixed bet on Bernoulli data. Design work (exact first-passage computation, exploratory, constructed) gave 0.909 detection within 100 labels at m_u = 0 with Ville and 0.873 at m_u = 0.05, short of T4. So c is calibrated exactly:

- ln W_n depends only on n and the count of ones k, so the first passage under x ~ Bernoulli(θ₀) is computed exactly by dynamic programming over (n, k).
- The DP runs until the residual bound Σ_alive P(n, k) · exp(ln W(n, k) − c) is below 10⁻⁸. That is Ville applied from each live state, so the reported probability plus the residual bounds the lifetime false-alarm probability from above. States below 10⁻¹⁸ are pruned, and their mass is added to the bound.
- c is the smallest value on a bisection in [0, ln(1/δ)] (tolerance 10⁻⁴) whose bound is ≤ δ. Since c ≤ ln(1/δ), the alarm is never later than Ville's.
- Validity under the conditional null: W is non-decreasing in each x_i, so a stream with P(x_i = 1 | past) ≤ θ₀ can be coupled below a Bernoulli(θ₀) stream path by path. Its crossing probability is at most the computed one.

λ is chosen from {0.5, 0.6, …, 1.0} × λ*, with λ* = (q₁ − θ₀)/(θ₀(1 − θ₀)) the Kelly bet for q₁ (capped below 1/θ₀). The rule picks the λ whose exact detection curve at q₁ reaches 0.9 in the fewest labels. That label count is the stated window w. Ties go to the smaller λ. The choice depends only on (α, δ, m_u), never on stream data.

The code is `lumen_stats::monitor`: `Design::new(null_mean, alternative, delta)`, `FixedBet` (observe, e-value, alarm index), and `first_passage(null_mean, q, bet, threshold, horizon)` for the tests and the simulation. `EProcess` is unchanged.

### 4.3 Label rate and delay

`certify monitor init RUN --label-rate r` records r, labels per day. The stated delay is w / r days: at `certified` with m_u = 0.05, w is about 100, so about 100 / r days. A stream is stale when the last batch with at least one label was added more than w / r days ago. Status shows the observed rate (labels per day since init) next to the stated one.

### 4.4 Stream batches

A stream batch is an ordinary Phase 8 run: `certify sample --from-log <record> --answers k --out B`, `certify build B`, labelled by two reviewers in `serve --certify B`. Controls are planted as usual. `certify monitor add RUN B`:

- refuses a batch whose `binding_sha256` differs from the certificate's, whose reviewers have not finished, which is the certificate's own run, which was already added (`run_sha256`), or whose request ids overlap the certificate run or an earlier batch;
- reads the union-of-two flags and the key, and turns each real answer released at the certified threshold into one observation, in key order (the sample order, already random). Controls are never observations. Answers with nothing released give no observation;
- records the batch's controls and misses beside the stream, for display only. m_u stays the certificate's; a batch miss rate above m_u is shown as a warning that the alarm may be late;
- feeds the observations to the e-process and stores the state.

After an alarm, batches are still accepted and the e-value is still shown, but the alarm stands until a new certificate is issued.

### 4.5 `monitor.json`

`RUN/monitor.json`, format `lumen-monitor/1`:

`certificate_sha256`, `preset`, `alpha`, `delta`, `miss_upper` (m_u), `null_mean` (θ₀), `alternative` (q₁), `bet`, `log_threshold` (c), `false_alarm_bound`, `window` (w), `detection` (0.9), `label_rate`, `delay_days`, `started_at`, `batches` (run path, `run_sha256`, `added_at`, `outcomes` as a string of `0` and `1` in observation order, controls, missed, request ids), `labels`, `flagged`, `log_wealth`, `alarm` (null or label index and time), `updated_at`.

`Monitor::load` checks the format and the certificate digest. The design fields are computed once at init and read by `serve` and `verify` without recomputation.

### 4.6 `certify status`

`lumen certify status RUN` keeps its labelling progress and adds one line:

- `monitor: unmonitored (no monitor.json)` / `(no labels yet)` / `(stream stale: last batch N days ago, stated delay D days)`;
- `monitor: healthy (labels L, flagged F, e-value E, alarm at e-value exp(c))`;
- `monitor: alarm (at label N on DATE, e-value E)`.

Each line also shows θ₀, w and r. The exit code stays 0. The state rule lives in `lumen-certify` (`Monitor::state(now)`), so the CLI, the server and the metrics agree.

### 4.7 `--on-alarm`

`verify --certificate C --monitor M` and `serve --certificate C --monitor M` load `monitor.json`. The monitor must bind to the same `certificate_sha256`, or start is refused (exit 5, like a stale certificate). `--on-alarm` needs `--monitor`.

When the state is `alarm`:

- `abstain` (default): `verified_text` is empty and no sentence is released.
- `exact`: the request is checked again with the exact backend (`check_exact`, no model), and only its supported sentences are released. This is release by verbatim quote, outside the certificate: `certificate.released` is `false` and the notice says so.
- `annotate`: release as certified, and mark the report.

`report.certificate` gains an optional `monitor` object: `state`, `labels`, `e_value`, and when in alarm, `action` and `notice`. When `--monitor` is given without `--on-alarm`, a startup notice says the default is `abstain`. A certificate without a monitor reports `state: "unmonitored"`.

`serve` re-reads `monitor.json` when its modification time changes, so a `monitor add` takes effect without a restart. The record log keeps the certified pipeline's report, so sampling stays unbiased under any action.

### 4.8 Metrics

`/metrics` adds, when a monitor is mounted: `lumen_monitor_state` (0 unmonitored, 1 healthy, 2 alarm), `lumen_monitor_labels`, `lumen_monitor_flagged`, `lumen_monitor_e_value`, `lumen_monitor_alarm_e_value` (exp(c)), `lumen_monitor_null_mean`, `lumen_monitor_window`, `lumen_monitor_label_rate`. With a certificate and no monitor, only `lumen_monitor_state 0` is shown.

### 4.9 Simulation (T4)

`crates/lumen-stats/examples/monitor.rs`, fresh seeds written in the results, run in the background in release mode. The `certified` design with m_u = 0.05 (θ₀ = 0.0475) is fixed here, before the acceptance run.

- Detection: 10,000 streams with true error 0.15 and joint miss 0.05 (flagged rate 0.1425) from the first label. Pass: alarm within 100 labels in ≥ 90% of runs.
- False alarm: 10,000 streams of 2,000 labels with true error 0.05 and joint miss 0.05 (flagged rate θ₀, the boundary). Pass: the exact lifetime bound is ≤ δ, and the Clopper-Pearson 95% lower limit of the simulated rate is ≤ δ (the simulation agrees with the bound).
- Exploratory rows: m_u = 0 and 0.10; a shift after 200 healthy labels; p = 0.04 with miss 0.01 (a healthy deployment); p = α with miss 0.01 below m_u (the conservative case of §4.1); the `high` design (1% to 3%).

Label type: constructed (simulation). Every number goes in the ledger.

## 5. Files

- `crates/lumen-stats/src/monitor.rs` (new), `ltt.rs` (`Answer::outcome`), `lib.rs`, `examples/monitor.rs`.
- `crates/lumen-certify/src/monitor.rs` (new), `issue.rs` (shared labelled reader), `error.rs`, `lib.rs`.
- `crates/lumen-verify/src/format.rs` (`MonitorInfo` on `CertificateInfo`).
- `crates/lumen-cli/src/main.rs`, `certify.rs`, `verify.rs`.
- `crates/lumen-server/src/certify.rs`, `api/verify.rs`, `api/routes.rs` (metrics).
- Docs: `docs/cli.md`, `docs/statistics.md`, `docs/api.md`, `CHANGELOG.md`, `docs/claims-ledger.md`, `docs/devlog/M38.md`, `benchmarks/monitor-sim/`.

## 6. Edge cases and errors

- A not-certifiable certificate: `monitor init` refuses it (nothing is released, so nothing can be monitored).
- `--label-rate` ≤ 0 or not finite: refused.
- A batch with no released answers adds no labels and is still recorded.
- θ₀ ≤ 0 (m_u = 1) cannot occur: the certificate refuses m_u ≥ 1.
- A design that cannot reach 0.9 detection within 100,000 labels is refused at init with the reason.
- `monitor.json` edited by hand: the digest check covers the certificate binding, not the state. On load, the stored `outcomes` are replayed, and a mismatch in labels, flags, log-wealth or alarm is refused.
- Clock skew: a batch dated before `started_at` is refused.

## 7. Compatibility

`report.certificate.monitor` is optional and skipped when absent, so `lumen-verify/0.1` reports without a monitor are unchanged. `certificate.json` is unchanged. The Phase 8 verdict-regression check must stay green: nothing here touches the verifier.

## 8. Testing strategy

- `lumen-stats`: the first passage against brute-force enumeration on short horizons; the calibrated threshold's bound ≤ δ and ≤ ln(1/δ); monotone in q; `FixedBet` matches the closed-form log-wealth; design is deterministic.
- `lumen-certify`: init, add, refusals (binding, duplicate, unfinished, own run), state transitions with injected times, recompute on load, `Answer::outcome` against `tally`.
- CLI: `certify status` lines for the three states; `verify --monitor` with abstain, exact and annotate; exit 5 on a mismatched monitor.
- Server: `/v1/verify` with a mounted monitor in alarm for each action, reload on change, metrics gauges.
- Local-only, no-LLM and zero-request tests stay as they are.
