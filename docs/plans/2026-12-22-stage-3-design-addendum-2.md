# Stage 3 design, addendum 2: no tagger selected

2026-12-22. Records the outcome of the tagger choice in section 5.1 of the [Stage 3 design](2026-12-22-stage-3-design.md). The preregistration is unchanged. Validation data only; no test data exists.

## Decision

No tagger is selected. The engine ships rules only. Eight int8 builds were measured and none passed every check in the run that counts, so the [closed list of recipes](2026-12-22-stage-3-tagger-recipes.md) ends here: no further recipe, no repeat and no changed check.

## Figures that count

First finished run of each build, 1,654 validation documents, AMD EPYC 7763 without VNNI. The limits are 200 MB, 700 MB and 400 ms. The raw files are in [`benchmarks/results/pii/tagger/`](../../benchmarks/results/pii/tagger/README.md).

| Build | Run | int8 MB | Peak MB | p95 ms per 1,000 characters | Spans that differ from 32-bit, five fixed sentences | Failed on |
|---|---|---|---|---|---|---|
| `ettin-68m`, `blocks` | 50991026899 | 74.4 | 254 | 490.6 | 0 | time |
| `ettin-68m`, `dynamic` | 50991026899 | 69.7 | 253 | 216.2 | 21 | int8 agreement |
| `openmed-small`, `blocks` | 50991026899 | 177.0 | 547 | 391.9 | 2 | int8 agreement |
| `openmed-small`, `dynamic` | 50991026899 | 171.9 | 566 | 190.9 | 16 | int8 agreement |
| `openmed-small`, `cells-blocks` | 51005077481 | 189.1 | 559 | 388.1 | 1 | int8 agreement |
| `openmed-small`, `rows-blocks` | 51005077481 | 177.4 | 548 | 387.2 | 1 | int8 agreement |
| `openmed-small`, `rows-wide` | 51005077481 | 173.4 | 544 | 356.9 | 1 | int8 agreement |
| `openmed-small`, `rows-dynamic` | 51005077481 | 172.5 | 541 | 188.0 | 7 | int8 agreement |

The three near misses differ by one `phone_number` span in the third sentence:

- `cells-blocks` loses span 19-21. The 32-bit model scores it 0.8042, just above the threshold of 0.80.
- `rows-blocks` and `rows-wide` add span 22-37. The 32-bit model scores it 0.7940, just below the threshold.

The engine uses no `phone_number` span from a tagger. The check still counts every label, because it was set before the results.

## Spread of the time

The first four builds were measured again in run 50998713395, on an Intel Xeon 6975P-C with VNNI. The files have the same SHA-256 hashes. This second run does not replace the first.

| Build | p95, first run | p95, second run |
|---|---|---|
| `ettin-68m`, `blocks` | 490.6 | 206.7 |
| `ettin-68m`, `dynamic` | 216.2 | 82.4 |
| `openmed-small`, `blocks` | 391.9 | 170.5 |
| `openmed-small`, `dynamic` | 190.9 | 79.4 |

The time depends on the processor by a factor of more than two. In the second run `ettin-68m` with `blocks` met every limit. It is not selected, because the first finished run counts.

## What a tagger would have added

| Validation | Primary recall | Name | Address | Non-English | TAB direct recall (precision) |
|---|---|---|---|---|---|
| Rules only | 0.926 | 0.525 | 0.779 | 0.336 | 0.905 (0.956) |
| With `openmed-small`, 32-bit | 0.981 | 0.965 | 0.934 | 0.893 | 0.986 (0.900) |

The first row is a local run of the engine at `6704b1b`. The second is the prototype with stored model spans. Neither has a run id, so both are estimates. The int8 spans of the three near misses give 0.981 in the same prototype.

## What changes in the design

- Sections 5.2 and 5.3: nothing is uploaded, `lumen pull` gets no tagger, and `OnnxTagger` is not built. The exporter and the measurements stay in the repository as the record.
- Section 7: the case "no model" is the only case. The version string is the rules version alone.
- Section 8: the share card says that names may be missed and lists possible names for the reviewer.
- Section 10: the scored run asks for primary recall of at least 0.96 on validation from the engine with the int8 model. Rules only reach 0.926, so that condition is not met and the build stops there. This addendum does not change the condition. Whether a rules-only engine gets the one scored run is a decision for the owner, to be recorded before any test data exists.

## Options that remain

1. Ship rules only, with the reviewer as the last check.
2. Measure `ettin-68m` with `blocks` under a time limit tied to a named processor. That changes a check after its result is known, so it needs the owner's approval and a new rule written first.
3. Look for another model, or fine-tune one. The design already asks for a separate preregistration for fine-tuning.
