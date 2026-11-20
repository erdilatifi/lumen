# m22-verifier-human-raw

100 claims. Raw labels written by the owner, no adjudication: human-labelled, one labeller.

| Verifier | κ 3-class | κ supported vs not | p50 ms | p95 ms | exact | trimmed | partial | negated | swapped | foreign |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| lexical | 0.53 [0.40, 0.66] | 0.66 [0.51, 0.79] | 0 | 2 | 0.85 | 0.93 | 0.15 | 0.85 | 0.80 | 0.90 |
| lexical unguarded | 0.18 [0.09, 0.28] | 0.22 [0.11, 0.33] | 0 | 2 | 0.85 | 0.93 | 0.15 | 0.00 | 0.20 | 0.90 |
| nli-deberta-v3-xsmall | 0.51 [0.39, 0.62] | 0.81 [0.68, 0.92] | 159 | 2504 | 0.85 | 0.93 | 0.15 | 0.75 | 0.67 | 0.90 |
| nli-deberta-v3-xsmall unguarded | 0.42 [0.30, 0.53] | 0.70 [0.55, 0.82] | 159 | 2504 | 0.85 | 0.93 | 0.15 | 0.70 | 0.27 | 0.90 |

## Provenance

- Pre-registered in `docs/prereg/2026-11-20-blind-answer-audit.md` (secondary measurement), run once on 2026-11-20 at commit 44e3050 with no change to the verifier and no threshold changed after the result.
- Command: `lumen-lab bakeoff --claims ../benchmarks/labels/claims-human.jsonl --verifiers lexical,nli-deberta-v3-xsmall --name m22-verifier-human-raw`. Bootstrap intervals 95%, 2,000 resamples, seed 7.
- The unguarded `nli-deberta-v3-xsmall` row reproduces the M4 raw-label result (0.42 / 0.70, `verifier-bakeoff-human.md`).
- The category columns compare the verifier with the owner's label within each construction kind, not with the construction label.
- Latency was taken while the machine ran other work and is not comparable with other runs.
