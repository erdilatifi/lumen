# Remaining-error profile on LLM-AggreFact dev

System `probe@923adf885082ecb23e650f7a68c25f69030dfa0a`, 9585 claims. No test read. Rule: `docs/prereg/2026-12-09-error-profile.md`.

## Verdict

- Retrieval: supported recall changes by -1.8 points from the shortest to the longest document tercile, mean over subsets (mechanism needs at most -5): no mechanism.
- Splitting and decomposition: 438 of 9585 claims (4.6%) and 237 of 2681 false rejections have more than one sentence; the oracle bound is +1.21 points of balanced accuracy (needs +1.0): qualifies.
- A try is justified for: splitting and decomposition.

False rejections 2681, false accepts 468. Single-sentence false rejections: best evidence score quantiles (10, 25, 50, 75, 90%) 0.000, 0.000, 0.000, 0.307, 0.896; 17.8% have a read with entailment at least 0.5.

## Reasons on false rejections

`no_entailing_passage` 1727, `number_mismatch` 217, `entity_mismatch` 199, `weakest_clause` 151, `negation_mismatch` 107, `low_margin` 54, `not_checkable` 14, `unsupported_language` 1.

## Typed guards by label (claims carrying the reason)

| reason | on supported claims | on unsupported claims |
| --- | ---: | ---: |
| `entity_mismatch` | 199 | 153 |
| `negation_mismatch` | 107 | 19 |
| `number_mismatch` | 217 | 201 |
| `unit_mismatch` | 0 | 1 |

## By subset

| subset | claims | supported share | false rejects | false accepts | multi-sentence | recall supported short / mid / long doc | BAcc |
| --- | ---: | ---: | ---: | ---: | ---: | --- | ---: |
| AggreFact-CNN | 459 | 87% | 227 | 15 | 271 | 43 / 43 / 44 | 58.9 |
| AggreFact-XSum | 777 | 51% | 278 | 29 | 0 | 22 / 28 / 35 | 60.9 |
| ClaimVerify | 1000 | 75% | 212 | 41 | 18 | 72 / 72 / 72 | 77.6 |
| ExpertQA | 1000 | 81% | 541 | 45 | 17 | 34 / 38 / 28 | 54.8 |
| FactCheck-GPT | 1000 | 17% | 96 | 62 | 28 | 35 / 52 / 39 | 67.5 |
| Lfqa | 1000 | 57% | 183 | 33 | 13 | 68 / 74 / 63 | 80.2 |
| RAGTruth | 1000 | 91% | 462 | 14 | 15 | 51 / 49 / 48 | 67.1 |
| Reveal | 1000 | 23% | 50 | 92 | 13 | 79 / 85 / 69 | 83.3 |
| TofuEval-MediaS | 1000 | 81% | 310 | 63 | 44 | 71 / 56 / 59 | 64.2 |
| TofuEval-MeetB | 1000 | 82% | 254 | 59 | 3 | 62 / 74 / 71 | 68.4 |
| Wice | 349 | 33% | 68 | 15 | 16 | 49 / 36 / 39 | 67.2 |
