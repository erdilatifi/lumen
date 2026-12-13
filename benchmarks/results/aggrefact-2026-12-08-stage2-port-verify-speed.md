# verify-speed

Label type: measured. One run per binary, same runner, base then head.

- Backend: `nli-deberta-v3-xsmall` (INT8 ONNX, CPU).
- Base commit: `d1bc228a82ccc0b7ca304f4f05f9e453a7f2b7e1`. Head commit: `5f1661021b91fa85ddb4b8ba1a8d7e025d6e354c`.
- Hardware: AMD EPYC 9V45 96-Core Processor, 4 logical cores; Linux-7.0.0-1020-azure-x86_64-with-glibc2.43.
- Release builds. Times exclude model loading.

| Set | Path | n sentences | Base sentences/s | Head sentences/s | Base p50 / p95 ms | Head p50 / p95 ms |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| human-adjudicated | server (lab verify-bench) | 100 | 8.08 | 7.78 | 35.2 / 481.1 | 36.0 / 493.6 |
| swaps | server (lab verify-bench) | 106 | 31.34 | 31.09 | 29.5 / 103.4 | 29.3 / 103.9 |
| construction | server (lab verify-bench) | 100 | 8.01 | 7.93 | 37.4 / 473.7 | 34.6 / 503.8 |
| short | batch (lumen verify) | 104 | 9.00 | 8.71 | 28.4 / 480.3 | 28.9 / 526.8 |
| long | batch (lumen verify) | 92 | 4.47 | 4.46 | 798.4 / 1608.4 | 828.4 / 1525.8 |
| long-question | batch (lumen verify) | 92 | 3.28 | 3.28 | 1138.2 / 2104.8 | 1122.6 / 2138.1 |

p50 and p95 are per claim on the server path and per request on the batch path (`short`: one claim per request; `long`: five claims and five passages).

## Verdicts, base against head

0 of 594 sentences change verdict. Largest score difference 0.0231; 3 sentences differ by more than 0.02.

| Labelled set | Supported-or-not agreement, base | head |
| --- | ---: | ---: |
| human-adjudicated | 94 of 100 | 94 of 100 |
| swaps | 101 of 106 | 101 of 106 |
| construction | 94 of 100 | 94 of 100 |
