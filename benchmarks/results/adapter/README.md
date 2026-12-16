# Adapter training measurements (PM-4)

Produced by `.github/workflows/adapter-linux.yml` on a GitHub `ubuntu-latest` runner: AMD EPYC 9V45, 4 threads, 16 GB RAM. The design asks for a 4-core, 5.8 GB machine; this is not that machine, so wall times are indicative and peak RSS is the figure that carries over.

The labels and rehearsal pairs are synthetic (random words, 2,000 of each, 3 epochs, batch 8, 256 tokens), and the Fisher diagonal uses 200 of them. The runs measure cost and check the export path. They say nothing about what an adapter learns.

## First run (`first/`, run 49788046056, commit 45bdde5)

| Mode | Training peak RSS | Peak through export | Training wall time | int8 to fp32 Spearman / largest gap | Swaps (champion 101 of 106) | Human (champion 94 of 100) |
| --- | --- | --- | --- | --- | --- | --- |
| untrained export | not trained | 2.39 GB | not trained | 0.9914 / 0.183 | 101 | 94 |
| head | 0.88 GB | 2.40 GB | 376 s | 0.9909 / 0.086 | 103 | 94 |
| BitFit | 2.12 GB | 3.00 GB | 2349 s | 0.9939 / 0.054 | 103 | 94 |
| LoRA | 2.24 GB | 3.00 GB | 2304 s | 0.9949 / 0.040 | 102 | 94 |

- **The 2.0 GB budget is missed** by BitFit and LoRA in this run.
- **P-B9 parity fails in all four exports**: Spearman passes, the largest gap is above 0.03. The untrained export fails too, so the gap comes from QInt8 quantisation of this checker, not from training.
- The untrained export matches the champion on both floor sets, so the export path loads and serves through `lumen`.
- Adapters trained on random labels also pass the swaps and human floors. These floors alone do not reject a badly trained adapter.

## Second run (`second/`, run 49806028156, commit bc05295)

The same inputs after lowering training memory: the Fisher diagonal is kept only for trained parameters, and the trusted, rehearsal and penalty terms are back-propagated one at a time.

| Mode | Training peak RSS | Peak through export | Training wall time | int8 to fp32 Spearman / largest gap | Swaps (champion 101 of 106) | Human (champion 94 of 100) |
| --- | --- | --- | --- | --- | --- | --- |
| untrained export | not trained | 2.44 GB | not trained | 0.9914 / 0.183 | 101 | 94 |
| head | 0.93 GB | 2.45 GB | 302 s | 0.9909 / 0.086 | 103 | 94 |
| BitFit | 1.64 GB | 2.45 GB | 1848 s | 0.9934 / 0.074 | 103 | 94 |
| LoRA | 1.69 GB | 2.45 GB | 1736 s | 0.9924 / 0.065 | 102 | 93 |

- **Training is within the 2.0 GB budget** of design 6.3 in all three modes.
- **The export step is not**: ONNX export, QInt8 quantisation and the parity check raise the process peak to about 2.45 GB. The budget is worded for training, but a machine needs this much to produce a backend.
- **P-B9 parity still fails in all four exports.**
- The LoRA candidate here loses one pair on the human set and fails the G2 ratchet. It was trained on random labels, and the same mode kept 94 in the first run, so repeated runs of one configuration can differ.

