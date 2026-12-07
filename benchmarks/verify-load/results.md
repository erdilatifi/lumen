# /v1/verify under open-loop load

- Date: 2026-12-07
- Machine: Linux 7.0.0-1020-azure, x86_64, 4 logical CPUs
- Load: 30 s per rate, 3 claims against 4 passages per request

| Verifier sessions | Offered rps | Sent | OK | Refused or failed | OK per second | p50 ms | p95 ms | Peak RSS MB |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | 4 | 120 | 120 | 0 | 4.00 | 228 | 243 | 377 |
| 1 | 8 | 240 | 132 | 108 | 4.38 | 395 | 459 | 379 |
| 1 | 16 | 480 | 126 | 354 | 4.17 | 451 | 488 | 379 |
| 2 | 4 | 120 | 120 | 0 | 4.00 | 231 | 253 | 600 |
| 2 | 8 | 240 | 177 | 63 | 5.88 | 249 | 266 | 602 |
| 2 | 16 | 480 | 203 | 277 | 6.73 | 255 | 265 | 602 |

## An audited request

500 sequential `POST /mcp` pings, each of which writes one audit row: p50 0.34 ms, p95 0.37 ms for the whole request, an upper bound on the cost of the write.
