# verifier-swap-guard-swaps

106 claims built from the Rust Book and Reference (`lumen-lab claims --swaps`, `benchmarks/labels/claims-swaps.jsonl`): 30 exact sentences that contain a number or a name, and 76 copies with one number or one name replaced. Labels by construction, not human labels. Per-construction columns are accuracy for supported vs not (`bakeoff --binary`), so a swapped claim counts as caught when it is Partial or Unsupported. Rows marked `unguarded` are the same verifier runs before the swap guard (`verify::assess` without `verify::guard`).

| Verifier | κ 3-class | κ supported vs not | p50 ms | p95 ms | exact | number-near | number-far | name-near | name-far |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| lexical | 0.17 [0.13, 0.22] | 0.61 [0.47, 0.75] | 0 | 1 | 1.00 | 1.00 | 1.00 | 0.00 | 1.00 |
| lexical unguarded | 0.00 [0.00, 0.01] | 0.01 [0.00, 0.03] | 0 | 1 | 1.00 | 0.00 | 0.05 | 0.00 | 0.00 |
| nli-deberta-v3-xsmall | 0.59 [0.45, 0.72] | 0.86 [0.74, 0.96] | 99 | 342 | 0.93 | 1.00 | 1.00 | 0.80 | 1.00 |
| nli-deberta-v3-xsmall unguarded | 0.58 [0.44, 0.71] | 0.76 [0.62, 0.89] | 99 | 342 | 0.93 | 0.94 | 0.95 | 0.80 | 0.85 |

## Reading

- Constructions. `number-near` takes another value from the same chunk, `number-far` a value absent from the chunk, `name-near` another name from the same chunk, `name-far` a name from another document that the chunk never mentions. Names are words that never appear in lowercase in the corpus prose; numbers follow the verifier's own rules (no list markers, nothing glued to a path).
- With `nli-deberta-v3-xsmall`, the guard raises κ for supported vs not from 0.76 [0.62, 0.89] to 0.86 [0.74, 0.96]. Unguarded, it calls 9 of the 76 swaps supported; guarded, 4.
- Gains: all 3 missed `name-far` swaps, plus the single missed `number-near` and `number-far` swap. Numbers are checked against the up to three premise sentences that support the claim, not the whole chunk, so a value taken from elsewhere in the same chunk is still caught.
- Not caught: 4 of 20 `name-near` swaps, by design. Names are checked against the whole cited chunk, so a name that the chunk mentions elsewhere passes. Checking names against the premise sentences instead would catch these but would also flag answers that use a name from an earlier sentence of the same passage; that trade-off is not measured here.
- No false downgrades on the 30 exact claims. The 2 exact claims called unsupported are NLI misses, identical with and without the guard. This set copies sentences verbatim, so it cannot show false downgrades on paraphrased answers, where a number written differently ("2,000" vs "two thousand") would be flagged.
- `lexical` alone calls all but one claim supported, because one replaced word barely changes the overlap; the guard alone then catches every number and `name-far` swap. Its 3-class κ is low because the guard answers Partial where the label is Unsupported.
- One run, 106 claims, one corpus; a few swapped sentences read oddly because the source prose had markup nearby.
