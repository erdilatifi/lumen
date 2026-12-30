# Statistics and certificates

The `lumen-stats` crate holds the statistics behind risk-controlled release. It is pure Rust, its only runtime dependency is `thiserror`, and its values match SciPy and published examples to 1e-9. This page says what a certificate claims, what it needs, and how far it was checked.

## What a certificate claims

A certificate says: among answers released at the chosen support threshold, the share with at least one wrong shown sentence is at most α, with probability at least 1 − δ over the labelled sample and the review controls. Two presets exist:

| Preset | α | δ |
| --- | --- | --- |
| `Plan::certified()` | 5% | 5% |
| `Plan::high()` | 1% | 1% |

## The risk unit is the answer

The certificate counts answers, not sentences. An answer is released at threshold τ when at least one of its sentences has support ≥ τ. It is an error when any shown sentence is flagged by a reviewer. Errors inside one answer are correlated, so a sentence-level bound would claim more than the data support; the coverage simulation measures that difference.

## Where δ goes

| Part | Share of δ |
| --- | --- |
| Synthetic control tier (reviewer miss bound) | δ/4 |
| Natural control tier (reviewer miss bound) | δ/4 |
| Fixed-sequence test over the threshold grid | δ/2 |

The chance that any part fails is at most δ/4 + δ/4 + δ/2 = δ.

## Reviewer controls

Reviewers miss errors. To bound how often, each review batch hides control sentences that are known to be unsupported: synthetic controls from the swap generator and natural controls from errors found earlier. With two reviewers and the union rule, a control is missed when neither flags it.

- Each tier's miss bound is the Clopper-Pearson upper bound at δ/4 over its batches. The larger of the two, m_u, is used.
- A threshold must then keep the answer bound below the target α(1 − m_u). If the true miss rate on real errors is at most m_u, the flagged error rate understates the true rate by at most that factor, so the target makes up for it. False flags only make the bound more conservative.
- A tier needs at least 60 controls. Controls may make up at most 20% of the sentences in any batch.
- The assumption is that the miss rate on real errors is at most the larger tier rate. The certificate states it, and the simulation runs a setting that breaks it.

With no misses, the miss bound is 13.6%, 7.0% and 4.3% for 30, 60 and 100 controls at the `certified` preset, and 18.1%, 9.5% and 5.8% at `high`.

## Fixed-sequence testing

The threshold grid is fixed before labelling, strictest first. Each threshold is tested in order with an exact binomial test at δ/2, and testing stops at the first failure. A threshold that releases no answer is skipped: it carries no evidence and cannot fail. The certificate uses the last threshold that passed. Fixed-sequence testing (Learn then Test, Bates et al. 2021) needs no multiplicity penalty, because nothing after the first failure is tested.

Every sampled answer is labelled, even if the strictest threshold does not release it, because a looser threshold may.

If no threshold passes, the result is `NotCertifiable`, with the α the data support at the strictest threshold that releases an answer. That figure is itself a 1 − δ upper bound.

## Planning the sample

`required_n(e, α, δ)` is the smallest number of released answers whose upper bound with e errors is at most α. `Plan::sample_size(c₁, e, m)` divides it by c₁, the share of answers released at the strictest threshold, which can be read from unlabelled traffic.

| Plan | 0 errors | 1 | 2 | 5 |
| --- | --- | --- | --- | --- |
| α = δ = 5% | 59 | 93 | 124 | 208 |
| α = δ = 1% | 459 | 662 | 838 | 1,307 |

With the answer bound at δ/2 and an assumed miss rate:

| Plan | Assumed miss rate | 0 errors | 1 | 2 |
| --- | --- | --- | --- | --- |
| `certified` | 0 | 72 | 110 | 142 |
| `certified` | 5% | 76 | 115 | 150 |
| `certified` | 10% | 81 | 122 | 158 |
| `high` | 0 | 528 | 740 | 924 |
| `high` | 5% | 556 | 779 | 973 |
| `high` | 10% | 587 | 823 | 1,027 |

If the first step releases fewer answers than the 0-error figure, it cannot pass. That is by design: it is what an under-sampled run looks like.

Every certificate carries a sensitivity table: the same procedure with the miss rate fixed at 0, 5%, 10% and 20%, labelled "assumed miss rate".

## What may enter a certificate

- Answers drawn uniformly at random and independently from the traffic (or a uniform sample from a population much larger than the sample). A batch drawn per document or per user breaks the binomial model; the simulation shows how much.
- Labels from reviewers, with controls in every batch.
- Nothing from the prediction-powered estimate. `ppi_mean` gives a point estimate with a normal interval for reporting; its type cannot be passed to `certify`.

## Strata

`certify_strata` gives each stratum (for example, a language or a document type) its own sample, controls and certificate. With `simultaneous = true` each runs at δ/K, so all K hold together. Strata are fixed before labelling, and every stratum is reported. The feature is off by default.

## Watching after release

- `ConfidenceSequence` is a betting confidence sequence for the mean of a [0, 1] stream. It is valid at every step, so it can be read as often as wanted.
- `EProcess` tests "the mean is at most θ₀" over a stream and raises an alarm when its wealth reaches 1/δ. Under the null it alarms with probability at most δ, however long it runs. The learning loop's drift alarm uses it with θ₀ = 0.05 and δ = 0.05 on the claims above the current cut. `crates/lumen-stats/tests/drift_alarm.rs` checks both sides on simulated streams in which every claim has a label. In use the alarm sees only audited claims that got a label. At the default audit rate of 0.02, 300 claims give about 6 labels, usually too few, so even a sudden, large drop can go unnoticed. In the preregistered run on real data, with abrupt switches between data sets, it raised no alarm in 15 drift runs, so the criterion of a median delay of at most 300 claims failed (`benchmarks/results/learnsim/README.md`).
- The certificate monitor (`lumen certify monitor`) is a fixed-bet e-process W = Π(1 + λ(x − θ₀)) on the flagged-sentence outcomes of a sampled label stream. θ₀ = α(1 − m_u) is the certificate's own target, with the same miss-rate correction, so a stream that looks like the certified data does not alarm. `Design` picks λ from fractions of the Kelly bet for the alternative 3θ₀ and calibrates the alarm level c exactly: the lifetime probability of ever crossing c under θ₀ is computed by first passage and kept at or below δ. This gives a lower alarm level than Ville's 1/δ (14.93 against 20 at `certified`) and a shorter window. The window is the first label count at which the alarm has fired with probability 0.9 under 3θ₀ (93 labels at `certified`, 712 at `high`); at a stated rate of r labels per day the stated delay is window / r days. A stream with no batch inside that delay is `unmonitored` again.
- Limits. Reviewers who miss fewer flagged sentences than m_u make the stream look worse than the certificate assumed, so a stream at α with good reviewers can alarm, and that alarm is correct for the flagged rate. A fixed bet loses wealth on every healthy label, so a shift after a long healthy stretch is caught late: after 200 healthy labels only 34% of shifts to 3θ₀ were caught within 100 labels in simulation (ledger row 65). Start a new stream epoch (a new `monitor init` after each re-certification) rather than running one monitor for ever. Results of the T4 simulation are ledger rows 62 to 65.
- Smallest detectable change. Measured on constructed streams (run 50831079518, `benchmarks/results/drift-recipe/`): the smallest raised flagged rate the monitor catches in at least 90% of streams, for a sudden change after the first third of N labels. At the default audit rate of 0.02, and only if every audited claim gets a label, N labels take N / 0.02 claims.

| Labels N | Claims | From a base rate of 0.05 | From a base rate of 0.10 |
| --- | --- | --- | --- |
| 15 | 750 | 0.55 | none up to 0.60 |
| 50 | 2,500 | 0.30 | 0.40 |
| 100 | 5,000 | 0.20 | 0.35 |
| 200 | 10,000 | 0.20 | 0.30 |
| 400 | 20,000 | 0.15 | 0.30 |

- Against other detectors. In the same run, CUSUM tuned per setting with the same false-alarm budget detected more often than the monitor in 64 of 80 changed cells, tied in 14 and won 2. The monitor is untuned.
- A second monitor with a design horizon (run 51104234212, `benchmarks/results/drift-6b/`) detected more often than a CUSUM retuned on a wider grid in 44 of 64 changed cells with 50 labels or more, tied in 20 and lost none. It was slower to alarm in 31 cells and faster in 23. It is the drift alarm of the corpus certificate below. The answer certificate keeps the monitor above.

## The chance that a claim is supported

With `learning.display` on, a trace can show, next to a claim, the chance that the claim is supported. The checker's raw score is a ranking number and stays as it is. The chance is fitted on the collection's own audit labels. It decides nothing: verdicts, cuts, withheld sentences and audit sampling are the same with it on or off. It is off by default, because its preregistered test (`docs/prereg/2026-12-22-display-probability.md`) has not been run yet.

**What the number means.** 70% means: of the claims in this collection that this checker scores like this one, about 70 in 100 are supported according to the reviewers. It is not a guarantee for one claim, and it is only as good as the labels. It is shown as a whole percentage from 1 to 99, never 0 or 100.

**Method.** Platt scaling: p = 1 / (1 + exp(−(a·x + b))), where x is the log-odds of the raw score. The starting point is a = 1 and b = 0, the raw score itself, each with a normal prior of deviation 1, so a few labels move the number only a little. The labels are the newest 1,000 trusted ones on audit-drawn claims, from the collection's current checker only. A label is used only if it came after the last drift alarm. Claims whose verdict was set by a rule and not by the score are left out of the fit and get no number.

**When it is shown.** The rule looks at 50 labels, then at 100, 200, 400 and so on, and not in between, because checking after every label would sooner or later pass by luck. At each look all of these must hold:

- There are supported and unsupported claims among the labels, from at least 5 answers.
- The fitted slope a is above 0, so a higher score never gives a lower chance.
- The chance is closer to the labels than the raw score. This is the difference in squared error under five-fold cross-validation, with all claims of one answer in the same fold. Its lower bound, the mean minus 1.96 standard errors by answer, must be above 0.

Until the first look the claim shows "not enough labels yet". After a look that fails it shows no number. The learning panel gives the reason, and says "waiting for the next fit" when there are enough labels and no learning step has run yet. A drift alarm withdraws the number until labels made after it pass a look. A change of checker withdraws it too, and the new checker starts with no labels. Claims that the earlier checker scored then show no number, because no more labels are collected for that checker. If the earlier checker returns, its fit returns without another look.

**Limits.** Labelled claims that still wait for a second reviewer or a decision are not in the fit, and they are probably the harder ones, so the chance can be somewhat too confident. The learning panel shows how many are waiting. A collection that changes slowly keeps its old fit until the next look or an alarm. Its reliability table is made from the labels the fit used, so it looks better than new claims would. The values `display_alpha`, `display_beta` and `prevalence` in calibration records belong to an earlier recipe and are not shown anywhere.

## Certifying what was not read

`lumen_stats::corpus` is for a different statement: no passage in the whole corpus contradicts this claim, although only a few passages were read. `lumen certify corpus` runs it from the command line, as a tool for developers. Answers and screens do not use it, and it has not been measured on real data (`docs/prereg/2026-12-22-corpus-certificate.md`).

**What it claims.** Among answers in which at least one claim is certified, the share with a certified claim that some passage of the corpus contradicts is at most α, with probability at least 1 − δ over the labelled sample and the review controls. It is a rate over answers, not a promise about one claim.

**How a claim is read.**

1. Every passage of the corpus gets a similarity score for the claim. `standardize` centres the scores on their median and divides them by their scaled median absolute deviation, so ordinary passages are roughly standard normal.
2. A `Model` assumes that a contradicting passage scores like a normal variable with mean μ and deviation 1, and that a share π of claims has one. Both come from a pilot set. From this, `reading` gives the order to read in, which is score order, and after each read without a flag the chance that an unread passage contradicts the claim.
3. The assurance of a claim is 1 minus that chance after the passages that were read before the checker's first flag, at most the budget.
4. `check` reads until the assurance reaches the certified threshold. It returns `Contradicted` at the first flag, `Certified` when it gets there, and `Undetermined`, without reading, when the budget cannot reach it. When the scores alone already put the chance low enough, it returns `Certified` with no read.

The model only ranks claims. The guarantee does not rest on it: a poor model certifies less often. The threshold is chosen by the same `certify` as above, with the assurance in place of the support score and "the corpus contradicts this claim" in place of the reviewer's flag. A review control is then a claim with a planted contradiction, and a miss is a reviewer who does not find it.

**What calibration needs.**

- A pilot set, used to fit the model and to choose the grid (`pilot_grid`), and a separate labelled sample.
- The checker's real verdicts, false flags included, for both. `calibration_sentence` takes them.
- For every labelled claim, the truth about the whole corpus, not only about the passages that were read.

The last point is the hard one. On a large corpus a reviewer cannot establish that no passage contradicts a claim. Planted contradictions give a known truth, but then the certificate is about contradictions of the planted kind.

**When it stops holding.** The certificate belongs to one corpus snapshot, retriever, checker, budget and model, and to claims like the calibration claims. `lumen certify corpus` checks this each time the certificate is used, as described next.

**Its three states.** A certificate is `valid`, `aged` or `withdrawn`. Every `status`, `check` and `watch` first compares it with the running setup and the collection.

- *The setup changed.* A different checker, checker setting, calibration, search setting, prompt or answer model withdraws it. So does another version of Lumen, because the checker's rules ship with the program.
- *The corpus changed.* The share of passages that were added, edited or removed since the certificate was issued is added to the bound it was issued with, and the certificate is `aged`. That bound was the upper limit on the error rate at the certified threshold, and the target is α(1 − m_u). When the sum passes the target, the certificate is withdrawn. The share is taken of the smallest size the corpus was seen to have, and a passage counts as changed for good, even if the edit is taken back.
- *The stream drifted.* Judged claims from later use feed a drift alarm: the monitor with a design horizon at 400 labels, against twice the target. Its chance of a false alarm is at most 5% for either preset. An alarm withdraws the certificate.

A withdrawn certificate stays withdrawn. It certifies nothing, and a new one needs a new name and new judgements. No state changes the threshold, α or the target. A change that is made and taken back between two uses is not seen.

The changed share is a rule for ageing, not a theorem. One new passage can contradict many claims, so a small share does not prove a small rise in the error rate. An `aged` certificate therefore has no proven bound for the corpus as it is now, and `status`, `check` and `watch` say so.

**A judgement has one purpose.** A claim is judged for calibration (the pilot), for the certificate, for evaluation (the drift stream) or for training. A second use is refused, also by another certificate in the same data directory, and so is a claim that someone judged in the review queue. Claims are compared by their words, ignoring case, spacing and the last punctuation mark. A certificate that failed has used its judgements too. The record is kept in the certificate files under `certificates/` in the data directory, so deleting one also deletes that memory.

**Read it next to the base rate.** If fewer than α of all claims are contradicted, a certificate can pass although reading added nothing.

**How far it was checked.** `cargo test -p lumen-stats --test corpus` simulates corpora of 300 passages with hidden contradictions, checker misses and false flags, and counts the runs whose certified threshold has a true risk above α. In each of the four settings that share must stay at or below δ. These are constructed data.

## Why a collection's cut can only tighten

Learning can move a collection's cut above the global cut. It cannot move it below. A looser cut needs a certificate that the error rate is at most 5%, and the gate first adds 0.055 to the measured rate, a charge for errors in the labels themselves. The charge alone is above 0.05, so no number of labels is enough. This is intended.

The charge decides how many labels a looser cut would need. With no error found, and 95% confidence:

| Charge | Labels without an error |
| --- | --- |
| 0 | 59 |
| 0.02 | 99 |
| 0.04 | 299 |
| 0.055 (in use) | not possible |

## Recipe search has shown no gain

A recipe holds the learning loop's own settings, such as its cuts and audit rate. Searching for a better one has not shown a gain, and the shipped recipe stays.

- **Second generation against first (run 49906284941).** It saved 0 labels on 11 subsets. Every recipe already met the target before its first label. With every label of the two learning slices, the best single cut beats the recorded verdicts by more than 1.0 point of balanced accuracy on 1 of 11 subsets.
- **Two constructed test surfaces (run 50831079518).** Lumen's search lost to random search, TPE and Gaussian-process search on regret, the distance from the best recipe, at 5, 10, 20 and 40 evaluations. It broke fewer constraints than they did.
- **The adapter's score (gate G-R1, on the items of run 50932636902).** One cut, fitted on the labels of half of a subset's evaluation claims and read on the other half, gained more than 1.0 point on 0 of 11 subsets. The gate needed 3.

By the rule written before the gate was computed, no further recipe search is run on this data. This does not prove that no recipe could pass. The gate has low power, because each cut is fitted on only 34 to 100 claims. Details are in `benchmarks/results/recipe/` and `docs/prereg/2026-12-22-recipe-headroom-6b.md`.

## How many answers show an error rate below 5%

An exact one-sided binomial test at 95% confidence, with no charge for label errors. The table gives the number of independent answers from which the test succeeds at least 80% of the time:

| True error rate | Answers |
| --- | --- |
| 3% | 694 |
| 3.5% | 1,260 |
| 4% | 2,869 |

The chance of success moves in steps as answers are added, so somewhat smaller samples can also reach 80%, but a few more answers can then drop below it again. Certifying several statements at once needs more.

## How far it was checked

The crate's values are checked against SciPy and published examples to 1e-9, with property tests for monotonicity and edge cases. The whole procedure, from sampling and review to the verdict, is checked by simulation: `cargo run --release -p lumen-stats --example coverage` writes `benchmarks/stats-coverage/`. The populations are constructed, so the coverage figures are measured on them, not on real traffic.

Each setting runs 10,000 times. A certificate is wrong when the true risk at its threshold is above α. The rules were fixed before the run: the 99.9% upper bound on the share of wrong certificates must be at most δ in every setting, and the settings where certificates should be possible must certify in at least half the runs.

| Setting | Wrong certificates (99.9% upper) | δ |
| --- | --- | --- |
| `certified`, risk above α at every threshold | 0.74% (1.04%) | 5% |
| `high`, risk above α at every threshold | 0.13% (0.28%) | 1% |
| `certified`, three strata, simultaneous | 0.18% (0.35%) | 5% |
| All informative, correlated and dip settings | 0 (0.07%) | 5% or 1% |

Certification rates were 89.92% (`certified`) and 83.07% (`high`) on the informative population, and 56.47% and 64.90% when errors cluster within answers. Reviewer misses lower these rates, not the coverage.

Two settings break the assumptions and are reported, not judged: a real miss rate four times the control rate, and a batch drawn by cluster. Neither produced a wrong certificate, but only because the constructed population has slack; the guarantee does not cover them.

Counting sentences instead of answers would bound a different quantity: in the clustered setting the true sentence error rate was 2.75% while the answer risk was 5.00%.

For the streams, the e-process raised a false alarm in 0.09% of 10,000 runs at the `certified` preset and none at `high`. At twice the target risk it alarmed in 96.78% of 1,000-label runs at `certified` (median 338 labels) but only 6.55% at `high`, whose null sits close to 2α. The confidence sequence missed the true mean at some step in at most 2.90% of 1,000 runs at δ = 5%.
