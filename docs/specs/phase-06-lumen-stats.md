# Phase 6 specification: `lumen-stats`

Status: draft 2, revised after review 1 (score 6/10; every finding resolved, see the table at the end of the review file). Roadmap: `docs/strategy/roadmap.md` revision 4, Phase 6 (§6), risk unit (§3.1), δ split and sample sizes (§3.2), label noise (§3.4), what may enter a certificate (§3.5), presets and fixed-sequence testing (§3.6). Review: `docs/specs/phase-06-lumen-stats-review.md`.

## 1. Problem

Lumen wants to issue a certificate of the form "at threshold τ, at most α of released answers contain an unsupported sentence, with confidence 1 − δ". Today it has no code that can do this correctly:

1. **The only exact bound is in Python and sentence-level.** `python/lumen_lab/stats.py` has a Clopper-Pearson upper bound found by bisection on a log-space binomial sum, used on sentence counts. Sentences inside one answer fail together (§3.1), so a binomial bound over sentences claims more confidence than it has.
2. **No threshold choice with a guarantee.** The release threshold is picked by eye from risk-coverage curves. Picking the loosest threshold whose estimate looks good and then quoting a bound for it is a selection effect.
3. **Reviewers miss errors.** Two reviewers who each miss 22% of errors still miss about 5% jointly; a bound on flagged errors is then a bound on the wrong quantity.
4. **Estimates and guarantees are mixed.** Nothing marks which numbers may enter a certificate (uniform random samples only, §3.5) and which may not (PPI++, active selection).
5. **No streaming statistics.** Phase 9 needs an alarm that keeps false alarms below δ no matter when anyone looks.
6. **No checked numbers.** Nothing is checked against reference values, and nothing shows by simulation that the whole procedure covers at the rate it claims.

## 2. Requirements

- **R1 Exact binomial bounds.** One-sided Clopper-Pearson bounds, the two-sided interval and the binomial CDF, from a regularized incomplete beta function written in Rust. Probabilities and quantiles match SciPy to 1e-9 absolute; `ln_gamma` matches to 1e-12 relative.
- **R2 Sample-size planning.** `required_n(e, α, δ)` returns the smallest n whose upper bound with e errors is at most α. It reproduces every number of the §3.2 tables. `Plan::sample_size` turns it into a number of answers to label.
- **R3 Answer unit.** The certificate counts answers. An answer is released at τ if at least one sentence has support ≥ τ; it is an error if any shown sentence is flagged.
- **R4 Label-noise correction.** Exactly two control tiers (synthetic, natural), each bounded at δ/4; m_u is the larger bound. A threshold passes only if its answer bound at δ/2 is at most α(1 − m_u). Fewer than 60 controls in a tier, or controls above 20% of any one batch's sentences, are rejected.
- **R5 Fixed-sequence Learn-then-Test.** A threshold grid fixed before labelling, strictest first, tested in order, stopping at the first failure; the certificate uses the last pass. No multiplicity penalty.
- **R6 Honest failure.** If no threshold passes, the result is "not certifiable" with the α the data support at the strictest threshold.
- **R7 Sensitivity table.** Every certificate carries the same procedure at assumed miss rates {0, 5%, 10%, 20%}, labelled "assumed miss rate".
- **R8 PPI++ mean for estimates.** Prediction-powered mean with tuned λ and a normal interval, aligned to the `ppi_python` package. Its type cannot be passed to a certificate.
- **R9 Anytime-valid streams.** A betting confidence sequence for the mean of a [0, 1] stream and an e-process for "mean ≤ θ₀", both valid at every time step.
- **R10 Mondrian strata.** Off by default; per-stratum samples, controls and certificates; a simultaneous option divides δ by the number of strata.
- **R11 Pure Rust, light.** One new crate, `thiserror` its only runtime dependency. Errors are values. No comments in code.
- **R12 Checked.** SciPy fixtures; PPI++ and betting fixtures from the reference packages where installable; property tests; a Python parity test; a release-mode coverage simulation of the whole certificate procedure, 10,000 runs per setting, with pass and power rules fixed in this document before the run.

## 3. Current architecture

- `python/lumen_lab/stats.py`: `binomial_cdf`, `clopper_pearson_upper` (returns 1.0 when n = 0 or k ≥ n), `clopper_pearson`, `wilson`, `sign_test`, `cluster_bootstrap`, `paired`. Sentence-level use only.
- `crates/`: no statistics code in Rust. The workspace already depends on `thiserror 2`, `fastrand 2`, `proptest 1`, `serde_json 1`.
- `docs/claims-ledger.md`: every published number with its label type.
- No certificate, controls, threshold grid or streaming monitor exists.

## 4. Proposed design

### 4.1 Crate and modules

`crates/lumen-stats`, a library. Runtime dependency: `thiserror`. Dev-dependencies: `proptest`, `fastrand`, `serde_json`.

| Module | Public contents |
| --- | --- |
| `special` | `ln_gamma`, `beta_inc`, `normal_quantile` (`gamma_p`, `gamma_q`, `normal_cdf` are crate-private) |
| `binomial` | `binomial_cdf`, `cp_upper`, `cp_lower`, `cp_interval`, `required_n`, `MAX_REQUIRED_N` |
| `noise` | `ControlBatch`, `ControlTier`, `MissBound`, `miss_bound` |
| `ltt` | `Sentence`, `Answer`, `ThresholdGrid`, `Step`, `FixedSequence`, `fixed_sequence` |
| `certificate` | `Plan`, `certify`, `Certificate`, `Verdict`, `Sensitivity`, `ASSUMED_MISS_RATES` |
| `mondrian` | `Stratum`, `certify_strata` |
| `ppi` | `ppi_mean`, `PpiEstimate` |
| `betting` | `ConfidenceSequence`, `EProcess` |
| `error` | `StatsError` |

Probabilities are `f64`, counts `u64`. Every public function validates its inputs and returns `Result<_, StatsError>`.

### 4.2 Special functions

- `ln_gamma(x)`, x > 0: Lanczos (g = 7, 9 coefficients) for x ≥ 0.5, reflection Γ(x)Γ(1 − x) = π/sin(πx) below, so the public function is accurate on all of x > 0.
- `beta_inc(a, b, x)`, a, b > 0, x ∈ [0, 1]: continued fraction by modified Lentz, symmetry I_x(a, b) = 1 − I_{1−x}(b, a) when x ≥ (a + 1)/(a + b + 2), prefactor in log space. Relative tolerance 1e-14, floor 1e-300, at most 100,000 iterations (the fraction needs O(sqrt(max(a, b))) terms, so 10⁸ is within reach); otherwise `NoConvergence`.
- `gamma_p`, `gamma_q`: series for x < a + 1, continued fraction otherwise, same tolerance and cap.
- `normal_cdf(x)` = ½ Q(½, x²/2) for x < 0 and ½ + ½ P(½, x²/2) otherwise.
- `normal_quantile(p)`, p ∈ (0, 1): bisection on `normal_cdf` over [−40, 40] until the midpoint equals one of the bounds. That is at most about 1,100 halvings and always terminates; the result is within one ulp of the root of the computed CDF.

### 4.3 Binomial

- `binomial_cdf(k, n, p)` = P(Bin(n, p) ≤ k) = I_{1−p}(n − k, k + 1); 1 when k = n.
- `cp_upper(k, n, δ)`: the (1 − δ) quantile of Beta(k + 1, n − k); 1 when k = n.
- `cp_lower(k, n, δ)`: the δ quantile of Beta(k, n − k + 1); 0 when k = 0.
- `cp_interval(k, n, level)`: tails of (1 − level)/2 on each side.
- Beta quantiles by bisection on `beta_inc` over [0, 1] until the midpoint equals a bound: always terminates, cannot leave [0, 1].
- The pass test of a step, and the search in `required_n`, use `binomial_cdf(e; n, α) ≤ δ`, which is exactly equivalent to `cp_upper(e, n, δ) ≤ α` and needs one `beta_inc` call and no quantile search, so tiny α keeps full relative precision. `cp_upper` is used only for reporting.
- `required_n(e, α, δ)`: smallest n ≥ e + 1 passing that test. The test is monotone in n, so doubling then bisection is exact. Beyond `MAX_REQUIRED_N` = 10⁸: `SampleTooLarge`.

### 4.4 Label noise (§3.4)

```
ControlBatch { controls: u64, missed: u64, sentences: u64 }
ControlTier { name: String, batches: Vec<ControlBatch> }
MissBound { upper: f64, binding_tier: usize, per_tier: [f64; 2] }
miss_bound(tiers: &[ControlTier; 2], δ_tier) -> MissBound
```

- A control is a sentence known to be unsupported, placed in a review batch without the reviewers knowing which. Synthetic controls come from the swap generator; natural controls are real errors found earlier. Controls are drawn from sentences the verifier would release.
- With two reviewers and the union rule, a control is missed when neither flags it. A tier's bound is `cp_upper(Σ missed, Σ controls, δ_tier)` over its batches; `m_u` is the larger tier bound.
- Checks: `missed > controls` in a batch is `MissedExceedsControls`; a batch with `controls > 0.2 · sentences` (sentences include the controls) is `ControlsOverCap`; a tier with fewer than 60 controls in total is `TooFewControls`. Holding batches, not totals, makes the 20% cap checkable as controls accumulate across rounds.
- Why α(1 − m_u): with joint miss rate m, the flagged answer-error rate is q = p(1 − m′) + (1 − p)·f_a, where m′ ≤ m is the chance that every shown error of an erroneous answer is missed and f_a is the chance a correct answer gets a false flag. So q ≥ p(1 − m). An upper bound U ≥ q with U ≤ α(1 − m_u) gives p ≤ α whenever m ≤ m_u. False flags only raise q; flags are final, so they make the bound conservative.
- The assumption: the joint miss rate on real errors is at most the larger tier rate. The certificate states it; the simulation runs a setting that breaks it.
- δ/4 per tier. The failure event {m > max U_k} lies inside {U_binding < m}, so δ_tier on one tier would do; two tiers at δ/4 each is conservative, keeps the δ arithmetic simple, and keeps the §3.2 tables valid. The gain from tightening is small (100 clean controls: 4.3% → 3.6%).

### 4.5 Fixed-sequence Learn-then-Test (§3.6)

```
Sentence { support: f64, flagged: bool }
Answer { sentences: Vec<Sentence> }
ThresholdGrid::new(Vec<f64>)      at least 2 points, strictly decreasing, each in [0, 1], no NaN
fixed_sequence(grid, answers, target, δ_ltt) -> FixedSequence
FixedSequence { steps: Vec<Step> }   chosen() -> Option<&Step>
Step { threshold, released: u64, errors: u64, upper: Option<f64>, passed: bool }
```

- At τ an answer is released if any sentence has support ≥ τ; it is an error if any shown sentence is flagged.
- Step j tests H_j: "risk among released answers at τ_j exceeds `target`". It passes when `released > 0` and `binomial_cdf(errors; released, target) ≤ δ_ltt`. `upper` is `cp_upper(errors, released, δ_ltt)` for the report, `None` when nothing was released. With `target = 0` nothing passes.
- Steps run in grid order and stop at the first failure; `steps` holds only the steps that ran. `chosen()` is the last step, if it passed, else the one before it, else `None`.
- Validity: each H_j is tested at δ_ltt in an order fixed before the data, stopping at the first non-rejection. Fixed-sequence testing controls the family-wise error at δ_ltt without a penalty (Bates et al., Learn then Test, 2021). Given how many sampled answers are released at τ_j, those answers are an i.i.d. sample from the released population, so the binomial test is exact.
- Every sampled answer is labelled, released at the strictest threshold or not, because it may be released at a looser one.
- Sample planning: step 1 sees only the answers released at the strictest threshold, a share c₁ of the sample. `Plan::sample_size(c₁, e_plan, m_assumed)` returns ⌈`required_n(e_plan, α(1 − m_assumed), δ/2)` / c₁⌉. c₁ comes from unlabelled traffic, since release needs no labels. A first step that releases fewer than `required_n(0, target, δ/2)` answers cannot pass, so the run is `NotCertifiable`; that is by design and is what users meet when they under-sample.

### 4.6 Certificate

```
Plan { alpha, delta }      Plan::new(α, δ), Plan::certified() = (0.05, 0.05), Plan::high() = (0.01, 0.01)
certify(plan, grid, answers, tiers: &[ControlTier; 2]) -> Certificate
Certificate { plan, miss: MissBound, target, sequence: FixedSequence, verdict: Verdict,
              sampled: u64, sensitivity: Vec<Sensitivity> }
Verdict::Certified { step: Step, released_share: f64 }
Verdict::NotCertifiable { certifiable_alpha: Option<f64> }
Sensitivity { assumed_miss: f64, verdict: Verdict }
ASSUMED_MISS_RATES = [0.0, 0.05, 0.10, 0.20]
```

- δ split: δ/4 per control tier, δ/2 for the fixed sequence. P(some step falsely passes or m_u < m) ≤ δ/2 + δ/4 + δ/4 = δ.
- `target = α(1 − m_u)`; 0 when m_u = 1.
- `released_share` is the share of sampled answers released at the chosen threshold: an estimate, outside the guarantee.
- `certifiable_alpha` = U₁/(1 − m_u), with U₁ = `cp_upper` at δ/2 at the strictest threshold; `None` when that threshold released nothing or m_u = 1. It is itself a 1 − δ upper bound on the risk at the strictest threshold.
- `sensitivity` reruns the fixed sequence with m_u fixed at each assumed rate and the answer bound at δ/2, so its numbers match the §3.2 "with m_u = 5%/10%" rows. It needs no controls and is always labelled "assumed miss rate".
- `answers` empty is `EmptySample`. `certify` does not depend on answer order.
- Certificates take answers from a uniform random sample drawn i.i.d. (or a uniform sample from a population much larger than the sample). A batch drawn per document or per user breaks the binomial model; the certificate states the i.i.d.-draw assumption, and the simulation reports a cluster-sampled batch. `Answer` has no weight field, and nothing from `ppi` converts to it (§3.5).

### 4.7 Mondrian strata

```
Stratum { name: String, answers: Vec<Answer>, tiers: [ControlTier; 2] }
certify_strata(plan, grid, strata: &[Stratum], simultaneous: bool) -> Vec<(String, Certificate)>
```

- Strata, their names and their sample sizes are fixed before labelling; every stratum's certificate is reported. Choosing which strata to report afterwards breaks the guarantee.
- Each stratum has its own sample and its own controls (at least 60 per tier per stratum). Controls are not shared.
- `simultaneous = false`: each certificate holds at 1 − δ on its own. `true`: each is run at δ/K, and all K hold together at 1 − δ. No strata is `EmptyStrata`.
- Off by default: nothing in the presets calls `certify_strata`.

### 4.8 PPI++ mean (estimates only)

```
ppi_mean(y: &[f64], f_labelled: &[f64], f_unlabelled: &[f64], level) -> PpiEstimate
PpiEstimate { estimate, lambda, std_error, lower, upper }
```

Following Angelopoulos, Duchi and Zrnic, PPI++ (2023), aligned with `ppi_python`'s `ppi_mean_ci`:

- n labelled, N unlabelled. λ̂ = Ĉov(y, f_l) / ((1 + n/N) · V̂ar(f_l ∪ f_u)), with the covariance over n and the pooled variance over (n + N − 1); clipped to [0, 1].
- θ̂ = λ̂ · mean(f_u) + mean(y − λ̂ f_l).
- std_error² = λ̂² Var(f_u)/N + Var(y − λ̂ f_l)/n, both variances over their count. Interval θ̂ ± z_{(1+level)/2} · std_error.
- If the fixture generator shows `ppi_python` uses different denominators, the Rust code follows the package and this section is corrected.
- Errors: `LengthMismatch` when y and f_l differ in length; fewer than 2 labelled points or no unlabelled point is `EmptySample`; NaN is `InvalidObservation`; level ∉ (0, 1) is `InvalidProbability`. Zero pooled variance gives λ̂ = 0.
- The interval is asymptotic. It is reported as an estimate with its method and never enters a certificate.

### 4.9 Betting confidence sequence and e-process

Following Waudby-Smith and Ramdas, "Estimating means of bounded random variables by betting" (JRSS-B, 2024).

`ConfidenceSequence::new(δ, grid_points)`, grid_points ≥ 2, stream x_t ∈ [0, 1]:

- Candidate means: half the points geometric on [10⁻⁶, 0.05], half uniform on (0.05, 1 − 10⁻⁶]; never exactly 0 or 1.
- μ̂_t = (½ + Σ_{i≤t} x_i)/(t + 1), σ̂²_t = (¼ + Σ_{i≤t} (x_i − μ̂_i)²)/(t + 1), σ̂²₀ = ¼.
- λ_t = sqrt(2 ln(2/δ) / (σ̂²_{t−1} · t · ln(t + 1))), predictable.
- Long bet min(λ_t, c/m), short bet min(λ_t, c/(1 − m)), c = ½. Log capitals ln K⁺_t(m), ln K⁻_t(m).
- Hedged capital K_t(m) = ½K⁺_t(m) + ½K⁻_t(m), a non-negative martingale at the true mean; m leaves the set once K_t(m) ≥ 1/δ (Ville).
- `interval()`: the smallest and largest candidates still in the set, rounded outward by one grid step (to 0 or 1 at the ends), intersected with every earlier interval. Rounding outward makes the reported interval contain every mean between grid points that the set has not excluded.

`EProcess::new(θ₀, δ)`, θ₀ ∈ (0, 1), for H₀: E[x_t | past] ≤ θ₀:

- μ̂_t = (θ₀ + Σ x_i)/(t + 1), σ̂²_t = (θ₀(1 − θ₀) + Σ (x_i − μ̂_{i−1})²)/(t + 1).
- λ_t = clip((μ̂_{t−1} − θ₀)/(σ̂²_{t−1} + (μ̂_{t−1} − θ₀)²), 0, c/θ₀) with c = ½ (aGRAPA). The bet is clipped, never the wealth.
- Wealth W_t = Π (1 + λ_i(x_i − θ₀)) > 0. Under H₀ it is a non-negative supermartingale, so P(sup W_t ≥ 1/δ) ≤ δ. `alarm()` is true from the first t with W_t ≥ 1/δ.
- Phase 9 use. The flagged rate is q = p(1 − m′) + (1 − p)f_a ≤ p + f_a. With a stated bound f_u on the per-answer false-flag rate, θ₀ = α + f_u keeps false alarms below δ whenever p ≤ α. The alarm has power once q > θ₀, which needs p(1 − m) > α + f_u; Phase 9 must state both.

### 4.10 Coverage simulation

`crates/lumen-stats/examples/coverage.rs`, run once, in release, in the background, after the code is reviewed:

```
cargo run --release -p lumen-stats --example coverage -- --runs 10000 --out benchmarks/stats-coverage
```

Seeded `fastrand`, single thread, memory below 100 MB. It writes `results.json` and `results.md` with each setting's wall time and the git commit. Each run's seed derives from the setting seed and the run index, so any run can be replayed.

**Grid.** τ ∈ {0.95, 0.90, …, 0.50}, 10 points.

**Populations.** N = 50,000 answers, 1–5 sentences each (uniform), generated once per setting from its seed. The true risk at each τ is computed exactly over the population from the true unsupported labels.

- **informative**: support s ~ U(0, 1); a sentence is unsupported with probability min(1, β(1 − s)³). β is found by bisection so that risk(0.75) = α.
- **within-answer correlated**: 2,000 question clusters of 25 answers. Cluster difficulty d ~ N(0, 0.5²), answer latent a ~ N(0, 0.5²), L = d + a. Each sentence: s = Φ(−L + 0.5ε₁), unsupported when L + 0.7ε₂ > θ, ε ~ N(0, 1). θ is found by bisection so that risk(0.75) = α.
- **null**: s ~ U(0, 1) independent of correctness; each answer is wholly unsupported with probability 1.01α, otherwise wholly supported. Risk at every τ is 1.01α, so any certificate is a coverage failure.
- **dip**: informative, plus sentences with s ∈ [0.85, 0.90) unsupported with extra probability chosen so that risk(0.85) = 1.5α while risk(0.80) < α. The fixed sequence must stop at 0.85; the run records how often it certifies past the dip.

**Reviewers.** Two reviewers per sentence, union rule, flags final.

- Misses on unsupported sentences: *none* (m = 0); *independent* (each reviewer misses 22.36%, joint m = 5%); *correlated* (per answer, with probability 0.2 the answer is hard and each unsupported sentence is missed jointly with probability 0.4, otherwise 0.025; joint m = 10%).
- False flags on supported sentences: each reviewer flags with f = 0.002 (`certified`) or 0.0005 (`high`). The output prints the false-flag floor 1 − (1 − f)^{2 s̄} next to the target, with s̄ the mean shown sentences per released answer at the loosest τ. A setting whose floor exceeds 0.3 × target is reported as a design error before any run counts.

**Controls.** Two tiers in batches within the 20% cap: 100 controls per tier for `certified`, 300 for `high`. The synthetic tier's miss rate is m/2, the natural tier's m.

**Plan.** c₁ is the population's release share at τ = 0.95. m_assumed = `cp_upper(round(m · controls), controls, δ/4)`. n_total = `Plan::sample_size(c₁, 2, m_assumed)`. The sample is drawn with replacement (exact i.i.d.).

**Run.** Draw, flag, build the tiers, `certify`. A run fails coverage when the verdict is `Certified` at τ with true risk(τ) > α.

**Acceptance settings (21).** {certified, high} × {informative, within-answer correlated, null} × {none, independent, correlated} (18); dip × {certified, high} with m = 0 (2); mondrian (1): three strata (informative, within-answer correlated, null), each with its own sample and controls, `simultaneous = true`, `certified`, m = 0; a run fails if any stratum's certificate is wrong.

**Reported settings (not acceptance).**

- assumption broken: informative, `certified`, real joint miss 20% while both tiers miss 5%.
- cluster-sampled batch: within-answer correlated, `certified`, m = 0, whole clusters drawn with replacement until n_total answers.
- sentence-unit contrast: within-answer correlated, m = 0, f = 0; Clopper-Pearson at δ over shown sentences at τ = 0.75 treated as i.i.d., against the true sentence error rate there.
- e-process: 10,000 streams of 1,000 answers per preset. x = flagged answer, from answers that are wrong with probability p (all shown sentences unsupported), missed with m = 0, and falsely flagged with the preset's f over 3 shown sentences. θ₀ = α + f_u with f_u = 1 − (1 − f)^{10}. Reported: false-alarm rate at p = α against δ, and median labels to alarm at p = 2α.
- confidence sequence: 1,000 runs × 1,000 steps at δ = 0.05, 400 candidate means, streams Bernoulli(0), Bernoulli(0.01), Bernoulli(0.3). Reported: time-uniform miscoverage against δ and the final width.

**Reported per setting:** noncoverage with its one-sided 99.9% Clopper-Pearson upper bound, certification rate, median chosen τ, mean n_total, target, false-flag floor, wall time.

**Rules, fixed before the run.**

- Expected: noncoverage at most about δ/2 (the size of the binomial test at δ/2), far lower where strict thresholds sit well below α.
- Coverage: an acceptance setting passes when the 99.9% upper bound on its noncoverage is ≤ δ.
- Power: in the four informative and within-answer correlated m = 0 settings, certification rate ≥ 50%. Any non-null acceptance setting with certification rate < 5% is uninformative and blocks acceptance. Null settings report their certification rate next to coverage.
- A setting that fails is investigated, not rerun with a new seed. A design change that follows is recorded in the devlog with the failing numbers.

**Cost.** About 2·10⁸ sampled answers in total, each a few RNG draws and a 10-step sweep: minutes on the laptop. The confidence-sequence row is about 2.4·10⁹ log evaluations, a few minutes.

### 4.11 Fixtures and parity

- `crates/lumen-stats/tests/fixtures/generate.py`, run with `uv run --no-project --with scipy --with numpy python generate.py`. It writes:
  - `special.json`: `gammaln` (x from 10⁻³ to 10⁶), `betainc` (a, b up to 10⁴), `norm.ppf`.
  - `binomial.json`: `binom.cdf`, `beta.ppf` uppers and lowers for k ∈ {0, 1, 2, 5, 10, n/2, n − 1, n}, n ∈ {1, 5, 30, 59, 60, 100, 459, 1,000, 10,000}, δ ∈ {0.05, 0.025, 0.0125, 0.01, 0.005, 0.0025}, and `required_n` found by search on SciPy's CDF.
  - `ppi.json`: seeded data and `ppi_python.ppi_mean_ci` / `ppi_mean_pointestimate` with λ̂, run with `--with ppi-python` when it installs.
  - `betting.json`: seeded streams and the log hedged capital at fixed candidate means, from `confseq` when it installs.
  - When a package does not install, the generator uses its own implementation written from the paper's equations, and the fixture and its ledger row say "self-implemented reference".
- Rust tests compare probabilities and quantiles to 1e-9 absolute and `ln_gamma` to 1e-12 relative. The §3.2 numbers (59/93/124/208, 459/662/838/1,307, 72/110/142, 76/115/150, 81/122/158, 528/740/924, 556/779/973, 587/823/1,027, and the zero-miss bounds 13.6/7.0/4.3 and 18.1/9.5/5.8) are written out in a test.
- `python/tests/test_stats_parity.py` reads `binomial.json` and checks `lumen_lab.stats.clopper_pearson_upper` and `clopper_pearson` on the rows with 1 ≤ n ≤ 1,000 to 1e-9, so the lab and the crate agree through one reference.

### 4.12 Documentation

- README crate table: a `lumen-stats` row.
- Book: `docs/book/src/statistics.md` (risk unit, δ split, controls, fixed sequence, sample planning, what may enter a certificate, the i.i.d.-draw assumption, the simulation result), linked from `SUMMARY.md`.
- `CHANGELOG.md`: an Unreleased entry.
- `docs/claims-ledger.md`: rows for the coverage results (constructed population, measured coverage) and the fixture agreement.
- `docs/devlog/M35.md`: results, decisions, owner items.

## 5. Files

New: `crates/lumen-stats/{Cargo.toml, src/{lib,error,special,binomial,noise,ltt,certificate,mondrian,ppi,betting}.rs, tests/{published,fixtures,properties,certificate}.rs, tests/fixtures/{generate.py,special.json,binomial.json,ppi.json,betting.json}, examples/coverage.rs}`, `benchmarks/stats-coverage/{results.json,results.md}`, `python/tests/test_stats_parity.py`, `docs/book/src/statistics.md`, `docs/devlog/M35.md`.

Changed: workspace `Cargo.toml`, `Cargo.lock`, `README.md`, `docs/book/src/SUMMARY.md`, `CHANGELOG.md`, `docs/claims-ledger.md`.

## 6. Edge cases and errors

| Case | Result |
| --- | --- |
| n = 0 in a bound | `EmptySample` (Python returns 1.0; parity skips n = 0) |
| k > n | `CountExceedsSample` |
| δ, α, level, θ₀, p outside (0, 1), or NaN | `InvalidProbability` |
| a, b, x invalid in special functions; grid_points < 2 | `InvalidArgument` |
| support NaN or outside [0, 1] | `InvalidScore` |
| grid with < 2 points, not strictly decreasing, NaN, duplicates, outside [0, 1] | `InvalidGrid` |
| stream or PPI value NaN, or stream value outside [0, 1] | `InvalidObservation` |
| PPI lengths differ | `LengthMismatch` |
| PPI < 2 labelled or 0 unlabelled; `certify` with no answers | `EmptySample` |
| missed > controls in a batch | `MissedExceedsControls` |
| controls > 20% of a batch | `ControlsOverCap` |
| tier with < 60 controls | `TooFewControls` |
| `certify_strata` with no strata | `EmptyStrata` |
| required n above 10⁸ | `SampleTooLarge` |
| continued fraction not converged | `NoConvergence` |
| answer with no sentences | never released, never an error (an abstention) |
| every control missed | m_u = 1, target 0, `NotCertifiable` with `certifiable_alpha = None` |

## 7. Compatibility

New crate only; no existing crate depends on it in this phase (Phases 7–9 wire it in). The Python `clopper_pearson_upper` is unchanged. No schema, API, config or wire-format change.

## 8. Testing strategy

- **Published** (`tests/published.rs`): the §3.2 numbers exactly.
- **Fixtures** (`tests/fixtures.rs`): every JSON value at the tolerances of §4.11.
- **Properties** (`tests/properties.rs`, `proptest`):
  - `beta_inc` in [0, 1] and non-decreasing in x; matches the binomial identity up to n = 10⁶.
  - `cp_lower ≤ k/n ≤ cp_upper`; `cp_upper` non-decreasing in k, non-increasing in n and δ; `binomial_cdf(k; n, cp_upper(k, n, δ)) = δ` within 1e-10.
  - `cp_interval` coverage, computed as an exact binomial sum, is ≥ level for n ≤ 50.
  - `required_n` is minimal, non-increasing in α and non-decreasing in e.
  - Fixed sequence: `chosen()` is the last pass of the leading run; data at thresholds after the first failure never change the result; splitting δ_ltt finer never certifies more.
  - `certify` is invariant to answer order; a larger m_u never turns "not certifiable" into "certified".
  - Simultaneous Mondrian equals single-stratum `certify` at δ/K.
  - Confidence sequence nested over time and inside [0, 1]; e-process wealth positive and starting at 1; under Bernoulli(θ₀) streams the e-process alarms in at most about δ of 2,000 streams (the heavy Ville check runs in the simulation).
  - PPI++ with constant predictions equals the labelled mean.
- **Unit tests** (`tests/certificate.rs`): batch checks, δ split arithmetic, `NotCertifiable` with the right certifiable α, the sensitivity table against §3.2, Mondrian δ division, `Plan::sample_size`.
- **Python**: `test_stats_parity.py`.
- **Simulation**: §4.10, once.

## 9. Risks

| Risk | Mitigation |
| --- | --- |
| Continued fraction inaccurate for very large a, b | Fixtures to 10⁴, binomial identity to 10⁶, 100,000-iteration cap, CDF test avoids quantile search |
| Simulation passes while testing nothing | False-flag floor check, power rules, null and dip populations, certification rate reported everywhere |
| Coverage within Monte Carlo noise of 1 − δ | 99.9% upper-bound rule; expected noncoverage stated in advance; no reruns |
| References share a misreading with the Rust code | Reference packages where installable; otherwise labelled self-implemented, written from the papers' equations |
| Miss-rate assumption fails in practice | Stated in the certificate; sensitivity table in every certificate; broken-assumption setting reported |
| Batches drawn per document | i.i.d.-draw assumption stated; cluster-sampled setting reported |

## 10. Alternatives considered

- **`statrs`**: pulls `nalgebra` and `rand`; three special functions do not earn that.
- **Bonferroni over the grid**: costs a factor of the grid size in δ; fixed sequence is free when the order is fixed in advance.
- **Sentence-level bounds**: invalid under within-answer correlation; kept as the simulation contrast.
- **Hoeffding or Bernstein bounds**: looser than Clopper-Pearson for counts.
- **Grid-free confidence sequence by root finding**: capital is not monotone in m in general; a grid with outward rounding is simple and valid.
- **One tier at δ/2 for the miss bound**: slightly tighter, but breaks the §3.2 tables; not worth it.

## 11. Acceptance criteria

1. `crates/lumen-stats` builds with `thiserror` as its only runtime dependency and no comments in code.
2. All fixture values match at the §4.11 tolerances; all §3.2 numbers are reproduced exactly.
3. Property tests pass.
4. `python/tests/test_stats_parity.py` passes.
5. The coverage simulation runs 10,000 runs per setting in release; every acceptance setting meets the coverage rule; the power rules hold; runtimes recorded; results committed under `benchmarks/stats-coverage/`.
6. `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check`, `uv run pytest`, `uv run ruff check .`, `uv run mypy lumen_lab` and the smoke gate pass.
7. README, book page, CHANGELOG, ledger rows and `docs/devlog/M35.md` are written.
