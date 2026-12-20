# B1 latency ladder: what each encoder size costs per claim

Stage B1 of [the plan](../../docs/plans/2026-12-beat-the-market.md), under P-B1 of [the pre-registration](../../docs/prereg/2026-12-13-beat-the-market.md). Timing only: the candidates have random 2-way heads, so no accuracy was read or recorded. Full data is in [btm-b1-latency.json](btm-b1-latency.json).

## Outcome of P-B1

The bounds are fast (p50 at or below 0.20 s, p95 at or below 1.70 s) and accurate (p50 at or below 0.73 s, p95 at or below 6.78 s).

| | 2 intra-op threads | 1 intra-op thread (today's default on this runner) |
| --- | --- | --- |
| Fast tier size | `deberta-v3-small` (p50 0.187 s, p95 1.20 s) | `deberta-v3-xsmall`, on the line (p50 0.200 s random head, 0.204 s shipped) |
| Accurate tier sizes | `deberta-v3-xsmall`, `-small`, `-base`, `ModernBERT-base` | `deberta-v3-xsmall`, `-small`, `ModernBERT-base` |

- At 2 threads the fast tier can be `small`-sized and the accurate tier can be `base`-sized. That needs the checker to run with 2 ONNX threads; the lite profile gives it 1 on a 4-core runner.
- `deberta-v3-base` at 1 thread misses the accurate bound by 8 ms (p50 0.738 s).
- No large model meets the accurate bound at any thread count: the best is `deberta-v3-large` at 0.985 s with 4 threads. The plan's fallback speed target is not needed, because smaller sizes meet the accurate bound.
- 4 threads are no faster than 2: these runners have 2 physical cores.
- The fast and accurate RAM limits (1.0 GB and 2.0 GB) hold for every size except `deberta-v3-large`, which peaks at 1.8 GB and so only fits the accurate limit.

## Results

1,100 claims: up to 100 per subset of the AggreFact dev split, seed 0, all 11 subsets. p50 and p95 are pooled over all claims, as in the M57 latency table the bounds come from.

| Model | Threads | p50 s | p95 s | Mean s | Subset-mean p50 / p95 s | Time vs shipped, same runner | Peak RSS MB | Fast | Accurate |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- |
| nli-deberta-v3-xsmall (shipped) | default | 0.220 | 1.60 | 0.48 | 0.34 / 1.45 | 1.00 | 447 | no | yes |
| nli-deberta-v3-xsmall | 1 | 0.204 | 1.53 | 0.41 | 0.34 / 1.16 | 1.00 | 447 | no | yes |
| nli-deberta-v3-xsmall | 2 | 0.157 | 0.97 | 0.28 | 0.24 / 0.78 | 0.69 | 448 | yes | yes |
| nli-deberta-v3-xsmall | 4 | 0.169 | 1.00 | 0.30 | 0.26 / 0.81 | 0.74 | 448 | yes | yes |
| rand-deberta-v3-xsmall | 1 | 0.200 | 1.57 | 0.49 | 0.43 / 1.24 | 1.04 | 433 | yes | yes |
| rand-deberta-v3-xsmall | 2 | 0.161 | 1.02 | 0.33 | 0.30 / 0.82 | 0.77 | 434 | yes | yes |
| rand-deberta-v3-xsmall | 4 | 0.173 | 1.05 | 0.34 | 0.31 / 0.85 | 0.81 | 434 | yes | yes |
| rand-deberta-v3-small | 1 | 0.299 | 2.03 | 0.54 | 0.48 / 1.46 | 1.34 | 487 | no | yes |
| rand-deberta-v3-small | 2 | 0.187 | 1.20 | 0.34 | 0.30 / 0.92 | 0.84 | 487 | yes | yes |
| rand-deberta-v3-small | 4 | 0.190 | 1.19 | 0.34 | 0.30 / 0.90 | 0.83 | 488 | yes | yes |
| rand-modernbert-base | 1 | 0.599 | 4.62 | 1.34 | 1.09 / 3.85 | 2.39 | 350 | no | yes |
| rand-modernbert-base | 2 | 0.367 | 2.73 | 0.80 | 0.66 / 2.20 | 1.70 | 347 | no | yes |
| rand-modernbert-base | 4 | 0.380 | 2.78 | 0.81 | 0.67 / 2.22 | 1.73 | 352 | no | yes |
| rand-deberta-v3-base | 1 | 0.738 | 6.23 | 1.65 | 1.36 / 4.64 | 2.84 | 736 | no | no |
| rand-deberta-v3-base | 2 | 0.474 | 3.58 | 0.97 | 0.81 / 2.69 | 1.64 | 738 | no | yes |
| rand-deberta-v3-base | 4 | 0.468 | 3.59 | 0.96 | 0.80 / 2.64 | 1.63 | 738 | no | yes |
| rand-modernbert-large | 1 | 1.822 | 16.19 | 4.24 | 3.60 / 11.51 | 6.77 | 684 | no | no |
| rand-modernbert-large | 2 | 1.052 | 8.61 | 2.33 | 1.97 / 6.25 | 4.11 | 681 | no | no |
| rand-modernbert-large | 4 | 1.048 | 8.59 | 2.31 | 1.97 / 6.20 | 4.11 | 679 | no | no |
| rand-deberta-v3-large | 1 | 1.662 | 13.95 | 3.88 | 3.35 / 10.45 | 8.20 | 1818 | no | no |
| rand-deberta-v3-large | 2 | 0.995 | 7.92 | 2.30 | 1.98 / 6.08 | 4.86 | 1819 | no | no |
| rand-deberta-v3-large | 4 | 0.985 | 7.62 | 2.23 | 1.93 / 5.83 | 4.83 | 1818 | no | no |

"Time vs shipped, same runner" is the candidate's total time divided by the shipped model's default-thread total in the same job, median over the 11 subsets. It is the figure to trust for comparing sizes, because different rows ran on different CPUs.

## Reading the numbers

- **Averaging over subsets instead of pooling would change the outcome.** Taking p50 per subset and then the mean, as the `BAcc` tables do, gives much higher p50s (the column above), because a few long-document subsets dominate the mean. Under that reading no size would meet the fast bound at any thread count, and at 2 threads the accurate tier would be `xsmall`, `small` and `ModernBERT-base`, without `deberta-v3-base` (0.81 s). Pooled is used because the bounds themselves (0.73 s, 6.78 s, 0.19 s) are pooled figures.
- **The sample is balanced**, 100 claims per subset, so its pooled percentiles are not those of the full dev split.
- **Every size got the same premises and the same number of passes.** How many passes Lumen makes depends on the scores, and random heads would have changed the path. The shipped model therefore ran first and recorded each (claim, premise, score); each candidate ran its real inference and then used the recorded score. Every job checked that sentence results were identical. A trained model will escalate more or less often than the shipped one, so its real time will differ.
- **Quantize with signed weights.** The first full run used uint8 weights and the candidates ran about 1.4 times slower than they should have: the same architecture as the shipped model took 1.44 times its time on the same runner. The shipped file uses signed per-channel int8 weights; with those, the ratio is 1.04. Trained models in later stages have to be quantized the same way.
- **Not measured:** batching chunks, fp32 against INT8. Lumen's verify path scores one premise per call, so batching would need a code change first.

## Method

- Models: `microsoft/deberta-v3-{xsmall,small,base,large}` (MIT) and `answerdotai/ModernBERT-{base,large}` (Apache-2.0), pinned revisions, 2-way head initialised with torch seed 0. Exported with the legacy exporter at opset 17 and `onnxruntime.quantization.quantize_dynamic`, `QInt8`, per channel. `lumen-lab backend-export` exports fp32 only, so [export.py](../latency/btm-b1/export.py) does the export and quantization. ModernBERT exported and ran without changes to Lumen.
- INT8 sizes: xsmall 87 MB, small 172 MB, base 244 MB, large 643 MB, ModernBERT-base 151 MB, ModernBERT-large 399 MB (shipped file: 87 MB).
- Checker: Lumen's verify path built from this branch with [score-tape.patch](../latency/btm-b1/score-tape.patch), `LUMEN_PROFILE=lite`, one claim at a time, `LUMEN_ONNX_THREADS` set to 1, 2 or 4. "default" is the variable unset, which gives 1 thread.
- Runners: GitHub `ubuntu-latest`, 4 logical CPUs, 16 GB. CPUs seen: AMD EPYC 7763, 9V74, 9V45; Intel Xeon Platinum 8370C, 8573C; Xeon 6973P-C, 6975P-C.
- Peak RSS is that of the checker process.

## Runs

| Run | What | Used here |
| --- | --- | --- |
| 49134558319 | 1 build, 6 exports, 77 timing jobs, signed weights | yes, every number above |
| 49133434435, 49133923347 | xsmall export profiling with synthetic inputs, no split read | found the weight-type cause |
| 49131598611 | shipped and uint8 xsmall at 1, 2 and 4 threads | diagnosis only |
| 49121884263 | first full run, uint8 weights | superseded |
| 49121243930 | failed on a Python 3.11 import error before any split read | no |

Every dev read is in `benchmarks/aggrefact/reads.jsonl` under milestone `btm-B1`. The test split was not read.

To run it again, push the branch to `btm-b1-runs` or dispatch the `btm-b1` workflow, download the `shards-*` artifacts, and run [report.py](../latency/btm-b1/report.py).
