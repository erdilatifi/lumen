# verifier-latency-idle

Label type: measured. Date: 2026-11-22.

Per-claim time of the live verifier, `nli-deberta-v3-xsmall` with the guard, on the 100 claims of `benchmarks/labels/claims-human-adjudicated.jsonl`. The labels are not used here; only the time is read. Command, run three times back to back:

```
target/release/lumen lab verify-bench benchmarks/labels/claims-human-adjudicated.jsonl --verifiers nli-deberta-v3-xsmall --out <file>
```

## Machine

- AMD Ryzen 7 5700U, 5.8 GB RAM, Windows 11, CPU only.
- Release build of the Phase 1 working tree on top of `422660d`. The verifier code is unchanged by Phase 1.
- Docker stopped, no Lumen server running, no build running. CPU load 6% and 1.4 GB free before the runs.

## Result

| Run | Claims | p50 ms | p95 ms | max ms | claims over 1 s |
| --- | --- | --- | --- | --- | --- |
| 1 | 100 | 93.4 | 1672.6 | 2284.8 | 13 |
| 2 | 100 | 93.9 | 1653.0 | 2230.6 | 13 |
| 3 | 100 | 93.8 | 1652.7 | 2281.8 | 14 |

## Reading

- p50 is 93–94 ms and p95 1.65–1.67 s, with little spread between runs.
- Every claim over 1 s ended with a `partial` verdict: the tail is the clause re-check of claims first read as not supported (ADR 0012). The same claims are slow in every run, so the tail is not model loading or noise.
- ADR 0012 reports 0.56–0.81 s p95 on the 100 constructed claims (`verifier-bakeoff-construction.md`). The two figures describe different claim sets and both stand.
- This file replaces the "109 ms p50 and 1.9 s p95" pair quoted before, which joined figures from two different runs.
