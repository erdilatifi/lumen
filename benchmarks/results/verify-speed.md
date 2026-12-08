# verify-speed

Label type: measured. One run per binary, same runner, base then head.

- Backend: `nli-deberta-v3-xsmall` (INT8 ONNX, CPU).
- Base commit: `cd05f963f0222e1eb89ca416904765f7c0cf3abc`. Head commit: `ab25b74c82547b0f5eae08d778eeab3cf1b2e443`.
- Hardware: AMD EPYC 9V45 96-Core Processor, 4 logical cores; Linux-7.0.0-1020-azure-x86_64-with-glibc2.43.
- From run 47998344984 of the `verify-speed` workflow, on PR #30: `main` before M57 against M57 as shipped (margin 0.35). Per-run files: `benchmarks/verify-speed/results/`. Runners differ in speed between runs, even with the same CPU model, so compare base and head within a run, not across runs.
- Release builds. Times exclude model loading.

| Set | Path | n sentences | Base sentences/s | Head sentences/s | Base p50 / p95 ms | Head p50 / p95 ms |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| human-adjudicated | server (lab verify-bench) | 100 | 10.53 | 7.35 | 38.6 / 390.6 | 38.3 / 527.0 |
| swaps | server (lab verify-bench) | 106 | 28.85 | 29.37 | 32.5 / 109.8 | 31.3 / 110.5 |
| construction | server (lab verify-bench) | 100 | 10.55 | 7.40 | 39.1 / 381.1 | 38.0 / 524.9 |
| short | batch (lumen verify) | 104 | 11.78 | 8.01 | 32.1 / 383.8 | 32.7 / 525.4 |
| long | batch (lumen verify) | 92 | 10.27 | 4.00 | 410.7 / 669.6 | 991.1 / 1685.9 |
| long-question | batch (lumen verify) | 92 | 6.96 | 2.92 | 634.7 / 951.8 | 1282.4 / 2385.4 |

p50 and p95 are per claim on the server path and per request on the batch path (`short`: one claim per request; `long`: five claims and five passages).

## Verdicts, base against head

3 of 594 sentences change verdict. Largest score difference 0.3605; 41 sentences differ by more than 0.02.

| Labelled set | Supported-or-not agreement, base | head |
| --- | ---: | ---: |
| human-adjudicated | 94 of 100 | 94 of 100 |
| swaps | 101 of 106 | 101 of 106 |
| construction | 94 of 100 | 94 of 100 |

| Set | Id | Base | Head |
| --- | --- | --- | --- |
| short | 53.0 | uncertain 0.9307 | supported 0.9307 |
| long | 10.3 | uncertain 0.9307 | supported 0.9307 |
| long-question | 10.3 | uncertain 0.9307 | supported 0.9307 |

The 3 changes are all `uncertain` to `supported` from the M57 margin (0.45 to 0.35). Five-claim requests take about two and a half times as long, because a claim no sentence settles now reads the whole passage in chunks.

## M57 at margin 0.05, run 47918363722

Label type: measured. One run per binary, same runner, base then head.

- Backend: `nli-deberta-v3-xsmall` (INT8 ONNX, CPU).
- Base commit: `cd05f963f0222e1eb89ca416904765f7c0cf3abc`. Head commit: `6c78c955ed7f70678188f3690802eac6172614c7`.
- Hardware: AMD EPYC 9V45 96-Core Processor, 4 logical cores; Linux-7.0.0-1020-azure-x86_64-with-glibc2.43.
- From run 47918363722 of the `verify-speed` workflow, on PR #30: `main` before M57 against M57 at margin 0.05, before the risk cap. Not the shipped code. Runners differ in CPU model between runs, so compare base and head within a run, not across runs.
- Release builds. Times exclude model loading.

| Set | Path | n sentences | Base sentences/s | Head sentences/s | Base p50 / p95 ms | Head p50 / p95 ms |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| human-adjudicated | server (lab verify-bench) | 100 | 13.13 | 9.23 | 30.5 / 316.1 | 29.8 / 426.7 |
| swaps | server (lab verify-bench) | 106 | 37.47 | 37.74 | 25.1 / 85.4 | 23.8 / 85.2 |
| construction | server (lab verify-bench) | 100 | 13.51 | 9.39 | 29.1 / 304.5 | 29.6 / 408.5 |
| short | batch (lumen verify) | 104 | 14.47 | 10.04 | 26.5 / 316.0 | 24.6 / 422.6 |
| long | batch (lumen verify) | 92 | 12.42 | 5.00 | 350.6 / 566.0 | 773.0 / 1365.0 |
| long-question | batch (lumen verify) | 92 | 8.86 | 3.72 | 489.0 / 733.4 | 1015.9 / 1862.8 |

p50 and p95 are per claim on the server path and per request on the batch path (`short`: one claim per request; `long`: five claims and five passages).

## Verdicts, base against head

8 of 594 sentences change verdict. Largest score difference 0.1485; 39 sentences differ by more than 0.02.

| Labelled set | Supported-or-not agreement, base | head |
| --- | ---: | ---: |
| human-adjudicated | 94 of 100 | 94 of 100 |
| swaps | 101 of 106 | 101 of 106 |
| construction | 94 of 100 | 94 of 100 |

| Set | Id | Base | Head |
| --- | --- | --- | --- |
| short | 53.0 | uncertain 0.9307 | supported 0.9307 |
| short | 91.0 | uncertain 0.7068 | supported 0.7068 |
| long | 10.3 | uncertain 0.9307 | supported 0.9307 |
| long | 14.3 | uncertain 0.6347 | supported 0.6347 |
| long | 18.1 | uncertain 0.7441 | supported 0.7441 |
| long-question | 10.3 | uncertain 0.9307 | supported 0.9307 |
| long-question | 14.3 | uncertain 0.6347 | supported 0.6347 |
| long-question | 18.1 | uncertain 0.7441 | supported 0.7441 |

The 8 changes are all `uncertain` to `supported` from the M57 margin (0.45 to 0.05). Five-claim requests take about twice as long, because a claim no sentence settles now reads the whole passage in chunks.

## M54, run 47806801562

Label type: measured. One run per binary, same runner, base then head.

- Backend: `nli-deberta-v3-xsmall` (INT8 ONNX, CPU).
- Base commit: `47f086991b0789d5d93c2e5017a55d6e4ca7223e`. Head commit: `0aacace8fea90c9185d56822acbcfbc16d1e7e05`.
- Hardware: AMD EPYC 9V74 80-Core Processor, 4 logical cores; Linux-7.0.0-1020-azure-x86_64-with-glibc2.43.
- From run 47806801562 of the `verify-speed` workflow. The head commit was amended to `7693536` to add the sign-off and documentation; the code is identical. Per-run files: `benchmarks/verify-speed/results/`.
- Release builds. Times exclude model loading.

| Set | Path | n sentences | Base sentences/s | Head sentences/s | Base p50 / p95 ms | Head p50 / p95 ms |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| human-adjudicated | server (lab verify-bench) | 100 | 5.19 | 5.29 | 60.2 / 949.7 | 58.9 / 872.8 |
| swaps | server (lab verify-bench) | 106 | 19.30 | 19.75 | 46.2 / 181.0 | 45.3 / 176.1 |
| construction | server (lab verify-bench) | 100 | 5.19 | 5.45 | 59.9 / 915.2 | 59.1 / 851.5 |
| short | batch (lumen verify) | 104 | 3.90 | 5.99 | 49.5 / 1207.5 | 48.6 / 851.7 |
| long | batch (lumen verify) | 92 | 3.16 | 5.13 | 1442.3 / 2156.9 | 853.7 / 1556.2 |
| long-question | batch (lumen verify) | 92 | 2.26 | 3.41 | 1799.7 / 2898.5 | 1294.1 / 2207.1 |

p50 and p95 are per claim on the server path and per request on the batch path (`short`: one claim per request; `long`: five claims and five passages).

## Verdicts, base against head

1 of 594 sentences change verdict. Largest score difference 0.6883; 21 sentences differ by more than 0.02.

| Labelled set | Supported-or-not agreement, base | head |
| --- | ---: | ---: |
| human-adjudicated | 94 of 100 | 94 of 100 |
| swaps | 101 of 106 | 101 of 106 |
| construction | 94 of 100 | 94 of 100 |

| Set | Id | Base | Head |
| --- | --- | --- | --- |
| short | 25.1 | unsupported 0.1537 | partial 0.2048 |
