# Grounding stage 3: atoms and aggregation on LLM-AggreFact dev

## Rule, fixed before the first measured run

Baseline: the stage 2 code (`6028850`, average BAcc 68.2 in run 47973537721), measured again in the same run.

Atoms: the verifier's sentences, split at `;`, `, and`, `, but`, `, while`, `while`, `, whereas`, `, although`, `, so`, `, which` and before a coordinated predicate. A claim with 2 to 6 atoms is atomised; every other claim keeps the baseline verdict. Each atom is scored by the verifier on the whole document (closest-3 and the gated set-cover premise) and, as a recorded variant, on its own set-cover premise.

Candidate, the only one that decides: noisy-AND over the atom scores, logit P = b0 + b1 min logit p + b2 mean logit p + b3 log m, fitted on dev-A (half of each subset, seed 0), with its cut fitted on dev-A. Min, product, mean and the "with cover" variants are reported and decide nothing.

Measured on dev-B. Go needs all of:

1. M57 keep rule: BAcc gain at least +0.5, or AUROC gain at least +0.005 with no BAcc loss. The BAcc gain is taken against the better of the baseline verdicts and a control that gives the baseline score its own dev-A cut on the atomised claims, so a gain from the threshold alone does not count.
2. p50 below 0.73 s, with an atomised claim costing the sum of its atom calls.
3. Admission: the lower 95% bound of I(Y; noisy_and | baseline score) on dev-B is above 0.005 bits.
4. Swaps: agreement not below the baseline's.

## Result

Stop: no Rust port. Failed: M57 keep rule, gain, admission. Run 48030549330, harness commit d0349249c3dd3ffb9dc3a844e4ac590fd898a97e, 9585 claims, 3835 in dev-B, 22.3% with 2 to 6 atoms.

| check | passed |
| --- | --- |
| M57 keep rule, gain | no |
| p50 below 0.73 s | yes |
| admission | no |
| swaps | yes |

- Noisy-AND against control on dev-B: BAcc +0.09 points (95% bootstrap -0.53 to +0.75); AUROC against baseline -0.0024.
- I(Y; noisy_and \| baseline score), dev-B: 0.0105 bits (95% 0.0018 to 0.0202).
- Latency, baseline p50: 190 ms.
- Latency, atoms p50: 190 ms.
- Latency, atoms p50, atomised claims: 359 ms.
- Swaps: baseline 100 of 106, noisy-AND 100.

## Aggregations on dev-B

| aggregation | BAcc | AUROC |
| --- | ---: | ---: |
| baseline | 66.10 | 0.7147 |
| control | 66.85 | 0.7147 |
| noisy-AND | 66.95 | 0.7123 |
| min | 66.85 | 0.7098 |
| product | 67.00 | 0.7116 |
| mean | 67.25 | 0.7101 |
| noisy-AND with cover | 67.01 | 0.7143 |
| min with cover | 67.03 | 0.7120 |
| product with cover | 67.15 | 0.7140 |
| mean with cover | 66.39 | 0.7115 |

## By subset, dev-B

BAcc, then AUROC. Shares are over all dev claims of the subset.

| subset | claims | atomised % | over 6 atoms % | baseline | control | min | product | mean | noisy-AND |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| AggreFact-CNN | 184 | 65.6 | 0.9 | 46.5 / 0.477 | 55.2 / 0.477 | 56.1 / 0.456 | 56.1 / 0.453 | 56.6 / 0.469 | 55.2 / 0.469 |
| AggreFact-XSum | 311 | 6.4 | 0.0 | 61.7 / 0.751 | 61.7 / 0.751 | 62.6 / 0.755 | 62.6 / 0.744 | 62.6 / 0.769 | 61.7 / 0.762 |
| ClaimVerify | 400 | 22.7 | 0.0 | 74.4 / 0.789 | 74.1 / 0.789 | 74.4 / 0.788 | 73.7 / 0.786 | 74.2 / 0.795 | 74.4 / 0.790 |
| ExpertQA | 400 | 34.2 | 0.2 | 53.2 / 0.492 | 54.0 / 0.492 | 55.0 / 0.502 | 54.1 / 0.507 | 54.5 / 0.498 | 53.7 / 0.502 |
| FactCheck-GPT | 400 | 5.1 | 0.0 | 66.5 / 0.791 | 67.3 / 0.791 | 67.9 / 0.790 | 68.1 / 0.789 | 68.1 / 0.782 | 68.1 / 0.787 |
| Lfqa | 400 | 27.8 | 0.0 | 79.9 / 0.866 | 79.6 / 0.866 | 77.3 / 0.847 | 78.5 / 0.847 | 79.8 / 0.863 | 78.6 / 0.858 |
| RAGTruth | 400 | 25.3 | 0.0 | 64.7 / 0.706 | 64.8 / 0.706 | 66.7 / 0.707 | 66.9 / 0.722 | 66.7 / 0.688 | 67.5 / 0.700 |
| Reveal | 400 | 3.0 | 0.0 | 82.5 / 0.897 | 82.5 / 0.897 | 82.5 / 0.897 | 82.5 / 0.897 | 82.5 / 0.897 | 82.5 / 0.897 |
| TofuEval-MediaS | 400 | 27.3 | 0.0 | 61.0 / 0.650 | 60.9 / 0.650 | 60.3 / 0.643 | 60.9 / 0.647 | 60.7 / 0.639 | 60.4 / 0.644 |
| TofuEval-MeetB | 400 | 23.5 | 0.0 | 69.9 / 0.742 | 68.9 / 0.742 | 66.7 / 0.725 | 66.7 / 0.732 | 68.2 / 0.732 | 67.4 / 0.734 |
| Wice | 140 | 28.1 | 0.0 | 67.0 / 0.702 | 66.4 / 0.702 | 65.9 / 0.697 | 67.0 / 0.702 | 65.9 / 0.681 | 67.0 / 0.691 |

## Reading

Against the baseline verdicts alone, noisy-AND is +0.85 points on dev-B. The control, which uses no atoms, is +0.75 over the same verdicts, so almost all of that comes from giving multi-atom claims their own cut. The admission check fails independently of the control. CNN gains over the baseline verdicts in the control as well, so the plan's CNN-only fallback does not apply to atoms.

Run 48030091440 failed at checkout of a short commit id and scored no claims.
