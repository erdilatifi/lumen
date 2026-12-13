# Grounding stage 6: certified abstention on LLM-AggreFact test

System `probe@923adf885082ecb23e650f7a68c25f69030dfa0a`, run 48057061785. Thresholds fitted on dev-A only; rule: `docs/prereg/2026-12-08-grounding-s6-abstention.md`.

Each cell is: share of claims decided, accuracy on them in %, 95% Clopper-Pearson interval.

- Signals: supported `raw`, unsupported `not_raw`.
- Strata kept: none.
- Average BAcc of the product verdict on every claim: 68.0.
- Average BAcc of the stage 5 override verdict on every claim: 70.5.
- Coverage, mean of subsets: 4.7%.

## Pooled

| | claims | decided supported | decided unsupported | decided in total |
| --- | ---: | --- | --- | --- |
| all | 8972 | 5.3% at 95.8 [93.5, 97.4] | 0.0% at n/a | 5.3% at 95.8 [93.5, 97.4] |

## Simultaneous bound

| | claims | decided supported | decided unsupported | decided in total |
| --- | ---: | --- | --- | --- |
| all | 8972 | 5.0% at 95.5 [93.2, 97.3] | 0.0% at n/a | 5.0% at 95.5 [93.2, 97.3] |

## By stratum

| | claims | decided supported | decided unsupported | decided in total |
| --- | ---: | --- | --- | --- |
| all | 8972 | 5.3% at 95.8 [93.5, 97.4] | 0.0% at n/a | 5.3% at 95.8 [93.5, 97.4] |

## By subset

| | claims | decided supported | decided unsupported | decided in total |
| --- | ---: | --- | --- | --- |
| AggreFact-CNN | 558 | 4.3% at 83.3 [62.6, 95.3] | 0.0% at n/a | 4.3% at 83.3 [62.6, 95.3] |
| AggreFact-XSum | 558 | 0.4% at 100.0 [15.8, 100.0] | 0.0% at n/a | 0.4% at 100.0 [15.8, 100.0] |
| ClaimVerify | 1000 | 12.6% at 96.0 [91.0, 98.7] | 0.0% at n/a | 12.6% at 96.0 [91.0, 98.7] |
| ExpertQA | 1000 | 0.5% at 100.0 [47.8, 100.0] | 0.0% at n/a | 0.5% at 100.0 [47.8, 100.0] |
| FactCheck-GPT | 1000 | 1.3% at 76.9 [46.2, 95.0] | 0.0% at n/a | 1.3% at 76.9 [46.2, 95.0] |
| Lfqa | 1000 | 12.8% at 100.0 [97.2, 100.0] | 0.0% at n/a | 12.8% at 100.0 [97.2, 100.0] |
| RAGTruth | 1000 | 3.8% at 100.0 [90.7, 100.0] | 0.0% at n/a | 3.8% at 100.0 [90.7, 100.0] |
| Reveal | 1000 | 5.5% at 89.1 [77.8, 95.9] | 0.0% at n/a | 5.5% at 89.1 [77.8, 95.9] |
| TofuEval-MediaS | 726 | 4.8% at 97.1 [85.1, 99.9] | 0.0% at n/a | 4.8% at 97.1 [85.1, 99.9] |
| TofuEval-MeetB | 772 | 6.0% at 97.8 [88.5, 99.9] | 0.0% at n/a | 6.0% at 97.8 [88.5, 99.9] |
| Wice | 358 | 0.3% at 100.0 [2.5, 100.0] | 0.0% at n/a | 0.3% at 100.0 [2.5, 100.0] |

## Thresholds

| side | stratum | threshold | dev-A decided | dev-A errors | bound |
| --- | --- | ---: | ---: | ---: | ---: |
| supported | all | 0.8463 | 275 | 7 | 0.0473 |
| unsupported | all | never | 0 | 0 | |
