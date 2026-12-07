# verify-speed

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
