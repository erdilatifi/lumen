# m22-verifier-human-adjudicated

100 claims. The owner's hand labels, with 24 of 100 corrected against the written rules by the AI coding assistant, which could see the construction labels and checker outputs; originals and reasons kept per claim. Not a blind human adjudication.

| Verifier | κ 3-class | κ supported vs not | p50 ms | p95 ms | exact | trimmed | partial | negated | swapped | foreign |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| lexical | 0.78 [0.67, 0.88] | 0.74 [0.61, 0.86] | 0 | 3 | 1.00 | 1.00 | 0.65 | 0.85 | 0.73 | 1.00 |
| lexical unguarded | 0.31 [0.21, 0.44] | 0.25 [0.15, 0.37] | 0 | 3 | 1.00 | 1.00 | 0.50 | 0.00 | 0.00 | 1.00 |
| nli-deberta-v3-xsmall | 0.79 [0.68, 0.88] | 0.85 [0.74, 0.94] | 330 | 4499 | 1.00 | 1.00 | 0.95 | 0.75 | 0.47 | 1.00 |
| nli-deberta-v3-xsmall unguarded | 0.68 [0.56, 0.79] | 0.74 [0.60, 0.87] | 330 | 4499 | 1.00 | 1.00 | 0.95 | 0.70 | 0.07 | 1.00 |

## Reading

- The guard now contradicts a claim when it matches an evidence window except for one swapped content word, or when it matches the evidence but drops or adds a negation (M22). Against the M4 baseline, `nli-deberta-v3-xsmall` goes from κ 0.68 to 0.79 over three classes and from 0.74 to 0.85 for supported vs not. Swaps caught go from 1 of 15 to 7 of 15; negations read correctly go from 14 of 20 to 15 of 20.
- No new false downgrades: exact and trimmed claims stay at 1.00, joined (partial) claims at 0.95.
- Latency is not comparable with M4. The machine was busy with other work during this run, and both runs here show p50 above 300 ms against 109 ms on an idle machine. Timings include the guard, so the `lexical` row, where the guard does nearly all the work, puts its cost at no more than 3 ms per claim.
- Measured once, 100 claims. Before the measurement, the rules were checked on 871 answer sentences from hosted models: 0 swaps and 0 negation flips fired on them.
