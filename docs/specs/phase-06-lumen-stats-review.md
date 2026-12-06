# Review of `phase-06-lumen-stats.md` (draft 1)

## Score: 6 / 10

The core procedure is statistically sound. The δ split (δ/2 + δ/4 + δ/4), fixed-sequence testing on iid sampled answers, and the correction q ≥ p(1 − m) are all valid, and the §3.2 numbers check out. The weakness is the verification. As written, the coverage simulation can pass while testing almost nothing: the false-flag rate and the sample plan make certification nearly impossible. The pass rule cannot tell a conservative procedure from a broken one. "Clustered" does not stress between-answer dependence. The e-process claim q ≤ p contradicts §4.4. The 1e-9 tolerance and the iteration caps are not achievable as stated for large arguments. The crate API has several small mismatches, which are fixable. The spec needs one more draft before the simulation is worth its compute.

## Blockers

**1. The simulation is vacuous: false flags make certification impossible, and there is no power floor.**
- Issue: §4.10 gives each reviewer a 0.02 false-flag rate on supported sentences, and flags are final. There is no minimum on the certification rate.
- Why: the union false-flag rate is 1 − 0.98² = 3.96% per sentence. An answer showing 3 sentences is falsely flagged about 11% of the time. That floor exceeds the corrected target (about 4.5% for `certified`, about 0.9% for `high`), so `cp_upper ≤ target` can never hold.
- Scenario: `certified`, informative population, m = 0. The flagged-answer rate is at least 11% at every threshold. No run certifies, and coverage is 100%. The 18 settings all "pass" with power near 0.
- Change: make the false-flag rate per reviewer a setting. Use 0.002 for `certified` and 0.0005 for `high`. Print the resulting false-flag floor next to the target, and require floor ≤ 0.3 × target. Add acceptance rules: in the three informative and clustered m = 0 settings, certification rate ≥ 50%; in null settings, certification rate is reported next to coverage; and a setting with certification rate < 5% is "uninformative", which blocks acceptance.

**2. Fixed-sequence planning starves step 1.**
- Issue: the sample is sized as `required_n(...) / c_mid` for the middle threshold, but the sequence starts at the strictest threshold and stops at the first failure.
- Why: the strictest threshold releases c₁ ≪ c_mid, so step 1 sees about 142 × c₁/c_mid answers. With c₁/c_mid = 0.1, that is 14 answers, and `cp_upper(0, 14, 0.025)` = 23% > 4.75%. Step 1 fails and the result is `NotCertifiable` by design. This is also what real users will meet.
- Change: state the planning rule in §4.5 and §4.10. n_total = required_n(e_plan, target, δ/2) / c₁, where c₁ is the released share at the first grid point. Add `Plan::sample_size(first_release_share, e_plan, m_u_assumed)` to `certificate`. The spec text must say that a first grid point releasing fewer than `required_n(0, …)` answers makes the run `NotCertifiable`. The simulation must plan from c₁ and report the resulting mean sample size.

**3. The e-process guarantee in §4.9 is wrong.**
- Issue: "flagged rate q ≤ p, so θ₀ = α keeps false alarms below δ" contradicts §4.4, which says false flags only raise q. In fact q = p(1 − m) + (1 − p)f. The EProcess text also has two other defects. The wealth is "clipped to [0, c/θ₀]": at θ₀ = 0.05 and c = ½ the cap is 10, below 1/δ = 20, so the alarm can never fire. And λ_t uses ln(2/δ), but `EProcess::new(θ₀)` takes no δ; δ appears only in `alarm(δ)`.
- Scenario: p = α = 1%, f = 0.4%. Then q ≈ 1.4% > θ₀, wealth grows, and the false-alarm rate tends to 1, not ≤ δ.
- Change: either require the Phase 9 stream to be adjudicated (no false flags), or set θ₀ = α(1 − m_l) + f_u with a bounded f_u and say so. Clip λ_t to [0, c/θ₀], never the wealth. Pass δ to the constructor. The simulation's e-process row must use the same false-flag rate as the main settings and report the false-alarm rate against δ.

## Major

**4. The pass rule cannot separate a conservative procedure from a broken one.**
- Issue: "point coverage ≥ 1 − δ".
- Why: for a procedure whose true noncoverage is δ, this is a coin flip: the Monte Carlo standard error of 10,000 runs is 0.22 points at δ = 5% and 0.10 points at δ = 1%. For this design the expected noncoverage is at most about δ/2 (the CP test size at δ/2), which is 11 standard errors from the limit at δ = 5% and 5 at δ = 1%. So the rule is fair here, but it also passes a bug that raises noncoverage to 0.99δ.
- Change: accept a setting only if the one-sided 99.9% Clopper-Pearson upper bound on its noncoverage is ≤ δ (about 3.1% for `certified`, about 0.9% for `high`, if true noncoverage is δ/2). A setting that fails is investigated, not rerun. State the expected noncoverage (≤ δ/2 + small) before the run.

**5. "Clustered" does not test dependence between answers.**
- Issue: §4.10 draws answers iid with replacement from N = 50,000, so the sample is iid whatever the cluster structure. Only within-answer correlation, already handled by the unit, varies.
- Why: real label batches are often drawn per document or user, and Clopper-Pearson over such a batch is invalid.
- Scenario: 10 clusters × 30 answers with intra-cluster correlation 0.3 and p = 6%. Noncoverage is well above the nominal 5%.
- Change: add a reported (non-acceptance) setting, "cluster-sampled batch", that draws whole clusters, and state the iid-draw assumption in the certificate. Rename the current setting "within-answer correlated".

**6. The 1e-9 claim and the numerical specification do not hold at large arguments.**
- `ln_gamma(1e6)` ≈ 1.3e7, so one ulp is 1.9e-9. Absolute 1e-9 on `gammaln` is impossible beyond x ≈ 1e6, whatever the code. Change: use 1e-9 absolute for probabilities and quantiles, and 1e-12 relative for `gammaln`.
- The continued fraction needs about sqrt(max(a, b)) iterations, so a = 1e8 needs about 1e4 and exceeds the 10,000 cap. Change: cap at 100,000, or limit the supported arguments to 1e6.
- Lanczos with g = 7 is accurate for x ≥ 0.5, but `beta_inc` is public and takes a > 0. Change: restrict a, b ≥ 0.5 with `InvalidParameter`, or add reflection.
- The Lentz tolerance of 1e-15 is about 4.5 ulp and can fail to converge from rounding noise. Change: use 1e-14 relative and FPMIN 1e-300.
- Bisection to an absolute 1e-15 bracket gives only about 1e-7 relative precision for p near 1e-8. Change: `fixed_sequence` should pass when `binom_cdf(errors; released, target) ≤ δ_ltt`. That is one `beta_inc` call, with no quantile search, and exactly equivalent to `cp_upper ≤ target`. Keep `cp_upper` for reporting.

**7. The confidence sequence on a uniform grid is invalid at the edges and too coarse for rare events.**
- Issue: `interval()` returns the extreme grid points still in the set.
- Why: a true mean between the last excluded and the first included grid point lies outside the reported interval, so miscoverage exceeds δ. A true mean of exactly 0 is never covered, because the grid is interior. A 1,000-point grid has resolution 0.001, which is 10% of α = 1%. The simulation row gives no run count or stream.
- Change: round outward by one grid step and return 0 or 1 when the extreme grid point is still included. Use a grid that is dense near 0 (geometric below 0.05). Specify 1,000 runs × 1,000 steps (about 2e9 `ln` calls, a few minutes) with streams Bernoulli(0), (0.01) and (0.3).

**8. API mismatches.**
- `Verdict::Certified` duplicates information already in `FixedSequence`. Drop `verdict` or drop `sequence.chosen`.
- δ/4 is hard-coded for "two tiers". Change: `certify` must require exactly two tiers (`WrongTierCount`) and use δ/(2·tiers.len()).
- `check_batch` cannot be enforced. Controls accumulate across rounds, and `ControlTier` carries only totals, so the 20% cap per batch is unverifiable. Change: `ControlTier` holds `Vec<BatchControls { controls, missed, batch_sentences }>`, and the cap is checked per batch.
- The roadmap says the sensitivity table is part of every certificate. Change: put `sensitivity: Vec<(f64, Verdict)>` into `Certificate`.
- `Preset` is policy, not statistics. Change: use `Plan::certified()` and `Plan::high()` constants, with no enum.

**9. The numpy references are not independent.**
- Issue: PPI++ and betting fixtures come from numpy code written by the same author.
- Change: generate PPI++ fixtures from the `ppi_python` package and betting fixtures from `confseq` where installable. Compare log capital at fixed m, not interval endpoints. If neither is installable, write that in the ledger row as "self-implemented reference".

## Minor

**10. Drop `gamma_p` and `normal_cdf`.** Nothing needs them: PPI++ needs only z-quantiles at fixed levels. Wichura AS241 for `normal_quantile` is about 30 lines and accurate to 1e-16. Keep `ln_gamma` and `beta_inc`. The 1e-15 bisection on [−40, 40] can also fail to terminate (ulp ≈ 3.5e-15 near 30), so cap it at 100 steps if it stays.

**11. Spec typos.** "Using t = 1 where ln(t+1) would be ln 2" is a no-op, because ln(1 + 1) is already ln 2. Remove it.

**12. Mondrian.**
- Strata and their sample sizes must be fixed before labelling. Choosing which strata to report after the fact breaks the guarantee.
- State whether controls are shared across strata. The spec says "its own controls", which means at least 120 controls per stratum.
- The simulation does not define the three strata's populations. Define them: one informative, one clustered, one null.
- `strata.len() == 0` must return `EmptyStrata`.

**13. Non-monotone population.** Add one risk curve with a dip (a strict threshold riskier than a looser one). It catches a "scan all, choose loosest passing" bug that monotone curves hide only partly.

**14. CPU and memory are fine, but state it.** Memory is below 100 MB. With 12 `cp_upper` calls per run at about 250 µs each (50 bisection steps), the 18 settings cost about 10 minutes. With finding 6's `binom_cdf` test it is about 10× less. The Python parity test sums up to 10⁴ terms × 100 bisection steps per call. For 432 fixture rows this is a few minutes, so restrict it to n ≤ 1,000.

**15. Missing error cases.**
- `WrongTierCount`
- `missed > controls`
- `LengthMismatch` for PPI inputs
- empty `f_unlabelled`
- `level` ∉ (0, 1)
- θ₀ ∉ (0, 1) for `EProcess`
- `grid_points < 2`
- NaN support scores or labels
- duplicate or NaN grid entries
- `sampled == 0`

**16. Missing property tests.**
- `certify` is invariant to answer order.
- Mondrian with `simultaneous` equals a single-stratum `certify` at δ/K.
- `required_n` is non-increasing in α and non-decreasing in e.
- The e-process under p ≤ θ₀ crosses 1/δ in at most δ of 10,000 streams (a Ville check).
- `cp_interval` coverage equals the exact binomial sum for n ≤ 50.
- Splitting δ_ltt more finely never certifies more.

**17. Optional tightening.** The m_u failure event {m > max Uᵢ} ⊂ {U_k < m_k} has probability ≤ δ_tier for the single binding tier, not 2δ_tier. δ/4 per tier is therefore valid but conservative. The gain is small (100 clean controls: 4.3% → 3.6%), and it would invalidate the roadmap §3.2 tables. Keep δ/4, and note why.

## Roadmap §6 acceptance coverage

- SciPy and published values to 1e-9: covered after finding 6.
- The 10,000-run simulation of the whole procedure: structurally present, but not meaningful until findings 1, 2, 4 and 5 are fixed.
- Property tests: present, to be extended per finding 16.

## Draft 2 resolution

| Finding | Resolution in draft 2 |
| --- | --- |
| 1 | False-flag rate per reviewer is a setting (0.002 `certified`, 0.0005 `high`); the floor is printed beside the target and must be ≤ 0.3 × target; power rule (≥ 50% certification in the four m = 0 informative and within-answer correlated settings) and the 5% "uninformative" rule block acceptance. |
| 2 | Planning starts from c₁, the release share at the strictest grid point: `Plan::sample_size(c₁, e_plan, m_assumed)`; a run whose first step cannot pass is `NotCertifiable` by design and the spec says so; the simulation reports the mean sample size. |
| 3 | `EProcess::new(θ₀, δ)`; the bet is clipped to [0, c/θ₀], never the wealth; θ₀ = α + f_u with the false-flag allowance stated; the simulation row uses the main false-flag rate and reports false alarms against δ. |
| 4 | A setting passes when the one-sided 99.9% Clopper-Pearson upper bound on its noncoverage is ≤ δ; expected noncoverage ≤ δ/2 is stated before the run; a failing setting is investigated, not rerun. |
| 5 | The setting is renamed "within-answer correlated"; a reported "cluster-sampled batch" setting draws whole clusters; the iid-draw assumption is stated in the certificate docs. |
| 6 | 1e-9 absolute for probabilities and quantiles, 1e-12 relative for `ln_gamma`; 100,000 iterations; reflection below 0.5; Lentz 1e-14 relative with floor 1e-300; the step test is `binomial_cdf ≤ δ_ltt`, with `cp_upper` kept for reporting. |
| 7 | Intervals are rounded outward by one grid step, with 0 or 1 at the ends; the grid is geometric below 0.05; the simulation row is 1,000 runs × 1,000 steps on Bernoulli 0, 0.01 and 0.3. |
| 8 | `Verdict::Certified` holds the chosen `Step`; `[ControlTier; 2]` enforces two tiers at δ/4 each; tiers hold per-batch controls and the cap is checked per batch; `sensitivity` is part of `Certificate`; `Plan::certified()` and `Plan::high()` replace the enum. |
| 9 | Fixtures come from `ppi_python` and `confseq` when they install; otherwise the ledger row says "self-implemented reference". |
| 10 | `gamma_p`, `gamma_q` and `normal_cdf` are crate-private; the quantile bisection stops when the midpoint equals a bound. |
| 11 | The ln(t+1) sentence is removed. |
| 12 | Strata and their sizes are fixed before labelling; each stratum has its own controls; the simulation defines one informative, one within-answer correlated and one null stratum; empty input returns `EmptyStrata`. |
| 13 | A dip population is an acceptance setting for both presets. |
| 14 | Memory and CPU cost are stated; the Python parity test uses rows with n ≤ 1,000. |
| 15 | `MissedExceedsControls`, `LengthMismatch` and `EmptyStrata` are added; the other cases map to existing variants. |
| 16 | All six properties are in the test list. |
| 17 | δ/4 per tier is kept for the roadmap tables, and the spec notes that it is conservative. |
