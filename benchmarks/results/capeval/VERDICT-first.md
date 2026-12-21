Capability evaluation, 2026-12-20
Commit: 6a5323b7f478120404c6ba2848ff96bdadc53193   Workflow run: 50629629329   Prereg: docs/prereg/2026-12-16-capability-eval.md (+ addenda: 2026-12-17-capability-eval-addendum-1.md, 2026-12-17-capability-eval-addendum-2.md, 2026-12-20-capability-eval-addendum-3.md)
Hardware: GitHub ubuntu-latest, cgroup cap 5,800 MB and 4 CPUs
Data: dev only; reads ledger lines added: 11 (0 outside the dev tier); frozen-set hashes unchanged: yes

Design built: 18 of 19 capabilities pass every conformance check; 1 fail at least one; 0 not built.
Design benefit: 2 of 9 efficacy hypotheses pass; 7 fail; 0 not measured.
Against the market: Lumen beats the best free rival on 0 of 9 comparisons, matches on 2, trails on 2, inconclusive on 1, no signal on 3, not run on 1.

## Capabilities

| Capability | Design | Conformance | Efficacy | Verdict | Best rival and outcome | Evidence |
| --- | --- | --- | --- | --- | --- | --- |
| Capture | 3.1 | C1 pass | - | Reached | - | benchmarks/results/capeval/conformance.json |
| Blind review | 4 | C2 pass | - | Reached | - | benchmarks/results/capeval/conformance.json |
| Label model | 5 | C3 pass | - | Reached | H-B mace: trails | benchmarks/results/capeval/conformance.json |
| Unbiased estimates | 5.4 | C4 pass | - | Reached | - | benchmarks/results/capeval/conformance.json |
| L1 calibration and cut | 6.1 | C5 pass | H1 fail, H4 pass, H6 fail | Built, benefit not shown | H-C venn_abers_05: no signal | benchmarks/results/capeval/conformance.json, benchmarks/results/learnsim/linux-s5.json |
| Drift control | 6.1 (c) | C6 pass | H6 fail | Built, benefit not shown | H-D page_hinkley: no signal | benchmarks/results/capeval/conformance.json, benchmarks/results/learnsim/linux-s5.json |
| Gates and rollback | 7 | C7 pass | - | Reached | - | benchmarks/results/capeval/conformance.json |
| L0 exact memory | 6.4 | C8 pass | H7 fail | Built, benefit not shown | H-E: not run | benchmarks/results/capeval/conformance.json, benchmarks/results/learnsim/linux-s5b.json |
| Near memory | 6.4 | C9 pass | - | Reached | - | benchmarks/results/capeval/conformance.json |
| Error routing | 6.5 | C10 pass | H9 pass | Reached | - | benchmarks/results/capeval/conformance.json, benchmarks/results/learnsim/linux-s7.json |
| Probes | 6.6 | C11 pass | - | Reached | - | benchmarks/results/capeval/conformance.json |
| Consolidation | 6.7 | C12 pass | - | Reached | - | benchmarks/results/capeval/conformance.json |
| L2 re-ranker | 6.2 | C13 pass | - | Reached | H-F lightgbm_clicks: inconclusive | benchmarks/results/capeval/conformance.json |
| L3 adapters | 6.3 | C14 pass | H2 fail, H3 fail | Built, benefit not shown | H-G shipped: matches; H-J shipped: matches | benchmarks/results/capeval/conformance.json, benchmarks/results/learnsim/linux-s7.json |
| Poisoning defences | 8 | C15 fail | H5 fail | Partly built | - | benchmarks/results/capeval/conformance.json, benchmarks/results/learnsim/linux-s7.json |
| Privacy and no network | 9 | C16 pass, C17 pass | - | Reached | H-H presidio: trails | benchmarks/results/capeval/conformance.json |
| Consent and sharing (local side) | 9, S8 | C18 pass | - | Reached | - | benchmarks/results/capeval/conformance.json |
| Recipe evolution | 9.4 | C19 pass | H8 fail | Built, benefit not shown | H-I optuna_tpe: no signal | benchmarks/results/capeval/conformance.json, benchmarks/results/recipe/linux-h8.json |
| Frozen sets untouched | 7 | C20 pass | - | Reached | - | benchmarks/results/capeval/conformance.json |
| Commons (S9) | 9.2 | - | - | Not measurable here | - | not built in this repository and needs many deployments |
| Federated adapters (F9) | 9.3 | - | - | Not measurable here | - | not built in this repository and needs many deployments |

## Head-to-head

| Comparison | Primary metric | Lumen | Best rival (chosen on selection data) | Δ (95% Holm interval) | Safety: Lumen / rival | Outcome | Claim allowed |
| --- | --- | --- | --- | --- | --- | --- | --- |
| H-B Label model | trusted-label error at matched yield | 0.062 | mace: 0.025 | -0.037 [-0.121, -0.006] | passes / passes | trails | Crowd-Kit's mace gives cleaner labels than Lumen's label model at equal yield. |
| H-C L1 calibration and certified cut | mean eval BAcc over collections | 69.1 | venn_abers_05: 69.1 | 0.000 [0.000, 0.000] | passes / passes | no signal: every paired unit is identical for both arms | none |
| H-D Drift alarm | median alarm delay in claims | never | page_hinkley: never | 0.000 [0.000, 0.000] | passes / passes | no signal: the statistic is never for both arms, so the scenario leaves the metric nothing to separate | none |
| H-E Verdict memory | - | - | - | - | - | not run (not measured) | none |
| H-F L2 re-ranker | recall at 4 on the eval slice | 0.941 | lightgbm_clicks: 0.932 | 0.009 [-0.002, 0.018] | passes / passes | inconclusive | none |
| H-G L3 adapters | mean dev-B BAcc over subsets | 67.0 | shipped: 67.0 | 0.000 [0.000, 0.000] | passes / passes | matches | After learning from 4167 simulated trusted labels, Lumen's checker matches shipped on dev BAcc while keeping every floor. |
| H-H Redaction | entity-level recall | 0.311 | presidio: 0.804 | -0.493 [-0.509, -0.476] | passes / passes | trails | Lumen trails presidio on entity-level recall. |
| H-I Recipe evolution | median held-out labels-to-target over folds | 0.000 | optuna_tpe: 0.000 | 0.000 [0.000, 0.000] | passes / passes | no signal: every paired unit is 0 for both arms, so the scenario leaves the metric nothing to separate | none |
| H-J Checker after learning, against static checkers | mean dev-B BAcc over subsets | 67.0 | shipped: 67.0 | 0.000 [0.000, 0.000] | passes / passes | matches | Lumen matches shipped on mean dev-B BAcc over subsets. |

## Rivals not run

- H-D nannyml_cbpe: not run (error): The test_size = 1 should be greater or equal to the number of classes = 2
- H-E gptcache_exact_claim: not run (not measured): no measured value on the report or the selection data
- H-E gptcache_exact_claim_evidence: not run (not measured): no measured value on the report or the selection data
- H-E gptcache_similar_0.8: not run (not measured): no measured value on the report or the selection data
- H-E gptcache_similar_0.9: not run (not measured): no measured value on the report or the selection data
- H-G hhem: not run (budget): its shard wrote no result: it hit its job timeout or failed (see its job log)
- H-G setfit: not run (budget): its shard wrote no result: it hit its job timeout or failed (see its job log)
- H-J hhem: not run (budget): its shard wrote no result: it hit its job timeout or failed (see its job log)

## Where Lumen goes beyond the rivals

- Blind review with planted controls: no shortlisted rival offers it (documented, not measured).
- Automatic rollback to the previous artefact: no shortlisted rival offers it (documented, not measured).
- Per-claim consent, signed packages and withdrawal: no shortlisted rival offers it (documented, not measured).

## Where Lumen trails

- H-B Label model: trails mace. Follow-up: close this gap on trusted-label error at matched yield.
- H-H Redaction: trails presidio. Follow-up: close this gap on entity-level recall.

## Findings recorded

- C14: the int8 export missed P-B9: spearman 0.9997, largest gap 0.0638 (rule: at least 0.99, at most 0.03); the exact fp32 export shipped, as design 6.3 and 6.11 say

## What this cannot show

- Every label-based comparison uses simulated reviewers, not real ones.
- The re-ranker comparison uses a planted retrieval signal and says nothing about real retrieval.
- The memory comparison uses a constructed repeat rate, not one from real traffic.
- No LLM-based system and no closed service was compared.

## Reading

Capabilities: 13 of 19 reached; conformance fails on C15. Head-to-head, Lumen trails on H-B (mace), H-H (presidio). These comparisons give no signal by construction, so they make no claim: H-C (venn_abers_05), H-D (page_hinkley), H-I (optuna_tpe). No outcome is claimed for H-E, H-F (lightgbm_clicks) (not run or inconclusive; see their rows).
