# verifier-swap-guard-construction

100 claims. Labels by construction (exact, trimmed, joined, negated, swapped, foreign), not human labels.

| Verifier | κ 3-class | κ supported vs not | p50 ms | p95 ms | exact | trimmed | partial | negated | swapped | foreign |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| lexical | 0.38 [0.27, 0.50] | 0.32 [0.21, 0.44] | 0 | 1 | 1.00 | 1.00 | 0.70 | 0.00 | 0.00 | 1.00 |
| nli-deberta-v3-xsmall | 0.70 [0.58, 0.81] | 0.74 [0.60, 0.87] | 113 | 467 | 1.00 | 1.00 | 1.00 | 0.70 | 0.07 | 1.00 |

## Reading

- Same 100 claims as `verifier-bakeoff-construction.md`, with the swap guard on: a Supported claim drops to Partial when one of its numbers is missing from the supporting premises, or a name or identifier is missing from the cited chunks.
- No regression: exact, trimmed and partial claims keep their scores and κ is unchanged. A first version counted numbers inside listing paths (`listing-12-03`) and trailing list markers as quantities and wrongly downgraded 2 of 20 exact claims; numbers glued to a word or path and a trailing enumerator are now ignored.
- No gain on this set either. Its swapped claims replace common lowercase words ("several different type random", "iterators each name"), which the guard does not look at. The guard targets the swaps that matter most in practice, numbers and named entities (FactCC, SummaC, ForceBench), and those are covered by unit tests, not by this set. `verifier-swap-guard-swaps.md` measures it on a set built from number and name swaps.
