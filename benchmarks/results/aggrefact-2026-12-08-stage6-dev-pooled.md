# Grounding stage 6: certified abstention on LLM-AggreFact dev-B

System `probe@923adf885082ecb23e650f7a68c25f69030dfa0a`, run 48052178300. Thresholds fitted on dev-A only; rule: `docs/prereg/2026-12-08-grounding-s6-abstention.md`.

Each cell is: share of claims decided, accuracy on them in %, 95% Clopper-Pearson interval.

- Signals: supported `raw`, unsupported `not_raw`.
- Strata kept: none.
- Average BAcc of the product verdict on every claim: 66.2.
- Average BAcc of the stage 5 override verdict on every claim: 68.1.
- Coverage, mean of subsets: 4.6%.

## Pooled

| | claims | decided supported | decided unsupported | decided in total |
| --- | ---: | --- | --- | --- |
| all | 3835 | 4.9% at 97.3 [93.9, 99.1] | 0.0% at n/a | 4.9% at 97.3 [93.9, 99.1] |

## Simultaneous bound

| | claims | decided supported | decided unsupported | decided in total |
| --- | ---: | --- | --- | --- |
| all | 3835 | 4.6% at 97.7 [94.3, 99.4] | 0.0% at n/a | 4.6% at 97.7 [94.3, 99.4] |

## By stratum

| | claims | decided supported | decided unsupported | decided in total |
| --- | ---: | --- | --- | --- |
| all | 3835 | 4.9% at 97.3 [93.9, 99.1] | 0.0% at n/a | 4.9% at 97.3 [93.9, 99.1] |

## By subset

| | claims | decided supported | decided unsupported | decided in total |
| --- | ---: | --- | --- | --- |
| AggreFact-CNN | 184 | 6.5% at 91.7 [61.5, 99.8] | 0.0% at n/a | 6.5% at 91.7 [61.5, 99.8] |
| AggreFact-XSum | 311 | 0.3% at 100.0 [2.5, 100.0] | 0.0% at n/a | 0.3% at 100.0 [2.5, 100.0] |
| ClaimVerify | 400 | 15.2% at 98.4 [91.2, 100.0] | 0.0% at n/a | 15.2% at 98.4 [91.2, 100.0] |
| ExpertQA | 400 | 1.5% at 100.0 [54.1, 100.0] | 0.0% at n/a | 1.5% at 100.0 [54.1, 100.0] |
| FactCheck-GPT | 400 | 0.0% at n/a | 0.0% at n/a | 0.0% at n/a |
| Lfqa | 400 | 12.5% at 100.0 [92.9, 100.0] | 0.0% at n/a | 12.5% at 100.0 [92.9, 100.0] |
| RAGTruth | 400 | 4.2% at 100.0 [80.5, 100.0] | 0.0% at n/a | 4.2% at 100.0 [80.5, 100.0] |
| Reveal | 400 | 2.8% at 81.8 [48.2, 97.7] | 0.0% at n/a | 2.8% at 81.8 [48.2, 97.7] |
| TofuEval-MediaS | 400 | 2.8% at 90.9 [58.7, 99.8] | 0.0% at n/a | 2.8% at 90.9 [58.7, 99.8] |
| TofuEval-MeetB | 400 | 4.5% at 100.0 [81.5, 100.0] | 0.0% at n/a | 4.5% at 100.0 [81.5, 100.0] |
| Wice | 140 | 0.0% at n/a | 0.0% at n/a | 0.0% at n/a |

## Thresholds

| side | stratum | threshold | dev-A decided | dev-A errors | bound |
| --- | --- | ---: | ---: | ---: | ---: |
| supported | all | 0.8463 | 275 | 7 | 0.0473 |
| unsupported | all | never | 0 | 0 | |
