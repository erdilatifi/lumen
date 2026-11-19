# M15 load: one CPU budget, ORT pools and admission control

## M12 baseline (before the CPU budget)

`benchmarks/load/m12-load.json`

| Offered rps | Sent | OK | p50 ms | p95 ms | p99 ms | Embed queue p95 | Rerank queue p95 | Verify queue p95 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | 61 | 61 | 800 | 1936 | 2778 | 0.5 | 0.0 | 0.2 |
| 2 | 115 | 115 | 95 | 1214 | 1886 | 0.3 | 0.0 | 0.3 |
| 4 | 235 | 235 | 249 | 1270 | 1633 | 9.7 | 0.0 | 11.6 |

Statuses: 1 rps 200: 61 · 2 rps 200: 115 · 4 rps 200: 235

## Global ORT pool (default), admission budget 20 s

`benchmarks/load/m15-load-global.json`

| Offered rps | Sent | OK | p50 ms | p95 ms | p99 ms | Embed queue p95 | Rerank queue p95 | Verify queue p95 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | 61 | 61 | 791 | 1800 | 2903 | 0.1 | 0.0 | 0.4 |
| 2 | 115 | 115 | 95 | 1308 | 1889 | 0.1 | 0.0 | 1.7 |
| 4 | 235 | 235 | 258 | 1329 | 1704 | 0.1 | 0.0 | 55.6 |

Statuses: 1 rps 200: 61 · 2 rps 200: 115 · 4 rps 200: 235

## Per-session ORT pools, admission budget 20 s

`benchmarks/load/m15-load-session.json`

| Offered rps | Sent | OK | p50 ms | p95 ms | p99 ms | Embed queue p95 | Rerank queue p95 | Verify queue p95 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | 61 | 61 | 780 | 2057 | 2762 | 0.2 | 0.0 | 0.2 |
| 2 | 115 | 115 | 105 | 1133 | 1809 | 0.4 | 0.0 | 1.2 |
| 4 | 235 | 235 | 230 | 1271 | 1543 | 10.9 | 0.0 | 14.2 |

Statuses: 1 rps 200: 61 · 2 rps 200: 115 · 4 rps 200: 235

## Global ORT pool, admission budget 1 s (shedding check, after the idle-server fix)

`benchmarks/load/m15-load-shed.json`

| Offered rps | Sent | OK | p50 ms | p95 ms | p99 ms | Embed queue p95 | Rerank queue p95 | Verify queue p95 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 4 | 235 | 173 | 652 | 1649 | 2093 | 11.5 | 0.0 | 17.5 |
| 8 | 465 | 428 | 50 | 1150 | 1935 | 0.5 | 0.0 | 196.9 |

Statuses: 4 rps 200: 173; 503: 62 · 8 rps 200: 428; 503: 37
