# m22-verifier-swaps

106 claims. Labels by construction (exact, trimmed, joined, negated, swapped, foreign), not human labels.

| Verifier | κ 3-class | κ supported vs not | p50 ms | p95 ms | exact | number-near | number-far | name-near | name-far |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| lexical | 0.45 [0.34, 0.56] | 0.85 [0.73, 0.94] | 0 | 1 | 1.00 | 1.00 | 1.00 | 0.65 | 1.00 |
| lexical unguarded | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 0 | 1 | 1.00 | 0.00 | 0.00 | 0.00 | 0.00 |
| nli-deberta-v3-xsmall | 0.62 [0.49, 0.75] | 0.89 [0.77, 0.98] | 283 | 1049 | 0.97 | 1.00 | 1.00 | 0.80 | 1.00 |
| nli-deberta-v3-xsmall unguarded | 0.57 [0.44, 0.70] | 0.77 [0.63, 0.89] | 283 | 1049 | 0.97 | 0.94 | 0.95 | 0.75 | 0.85 |

## Reading

- Same 106 claims as `verifier-swap-guard-swaps.md`, with the M22 guard added. With `nli-deberta-v3-xsmall`, κ for supported vs not goes from 0.86 to 0.89. One more `name-near` swap is caught, so 3 of 20 now pass instead of 4.
- No false downgrades: the 1 exact claim called unsupported is an NLI miss, and it gets the same result without the guard.
- Latency was measured while the machine was busy with other work, so it is not comparable with earlier runs.
