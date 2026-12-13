# Grounding stage 6: certified abstention on LLM-AggreFact dev-B

System `probe@923adf885082ecb23e650f7a68c25f69030dfa0a`, run 48052178300. Thresholds fitted on dev-A only; rule: `docs/prereg/2026-12-08-grounding-s6-abstention.md`.

Each cell is: share of claims decided, accuracy on them in %, 95% Clopper-Pearson interval.

- Signals: supported `p`, unsupported `not_p`.
- Strata kept: named.
- Average BAcc of the product verdict on every claim: 66.2.
- Average BAcc of the stage 5 override verdict on every claim: 68.1.
- Coverage, mean of subsets: 1.8%.

## Pooled

| | claims | decided supported | decided unsupported | decided in total |
| --- | ---: | --- | --- | --- |
| all | 3835 | 2.0% at 100.0 [95.4, 100.0] | 0.0% at n/a | 2.0% at 100.0 [95.4, 100.0] |

## Simultaneous bound

| | claims | decided supported | decided unsupported | decided in total |
| --- | ---: | --- | --- | --- |
| all | 3835 | 2.0% at 100.0 [95.4, 100.0] | 0.0% at n/a | 2.0% at 100.0 [95.4, 100.0] |

## By stratum

| | claims | decided supported | decided unsupported | decided in total |
| --- | ---: | --- | --- | --- |
| named=0 | 1456 | 5.4% at 100.0 [95.4, 100.0] | 0.0% at n/a | 5.4% at 100.0 [95.4, 100.0] |
| named=1 | 2379 | 0.0% at n/a | 0.0% at n/a | 0.0% at n/a |

## By subset

| | claims | decided supported | decided unsupported | decided in total |
| --- | ---: | --- | --- | --- |
| AggreFact-CNN | 184 | 0.5% at 100.0 [2.5, 100.0] | 0.0% at n/a | 0.5% at 100.0 [2.5, 100.0] |
| AggreFact-XSum | 311 | 0.0% at n/a | 0.0% at n/a | 0.0% at n/a |
| ClaimVerify | 400 | 6.2% at 100.0 [86.3, 100.0] | 0.0% at n/a | 6.2% at 100.0 [86.3, 100.0] |
| ExpertQA | 400 | 1.2% at 100.0 [47.8, 100.0] | 0.0% at n/a | 1.2% at 100.0 [47.8, 100.0] |
| FactCheck-GPT | 400 | 0.0% at n/a | 0.0% at n/a | 0.0% at n/a |
| Lfqa | 400 | 8.2% at 100.0 [89.4, 100.0] | 0.0% at n/a | 8.2% at 100.0 [89.4, 100.0] |
| RAGTruth | 400 | 1.8% at 100.0 [59.0, 100.0] | 0.0% at n/a | 1.8% at 100.0 [59.0, 100.0] |
| Reveal | 400 | 0.5% at 100.0 [15.8, 100.0] | 0.0% at n/a | 0.5% at 100.0 [15.8, 100.0] |
| TofuEval-MediaS | 400 | 0.0% at n/a | 0.0% at n/a | 0.0% at n/a |
| TofuEval-MeetB | 400 | 1.2% at 100.0 [47.8, 100.0] | 0.0% at n/a | 1.2% at 100.0 [47.8, 100.0] |
| Wice | 140 | 0.0% at n/a | 0.0% at n/a | 0.0% at n/a |

## Thresholds

| side | stratum | threshold | dev-A decided | dev-A errors | bound |
| --- | --- | ---: | ---: | ---: | ---: |
| supported | named=0 | 0.9292 | 125 | 0 | 0.0237 |
| supported | named=1 | never | 0 | 0 | |
| unsupported | named=0 | never | 0 | 0 | |
| unsupported | named=1 | never | 0 | 0 | |
