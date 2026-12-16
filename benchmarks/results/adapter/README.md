# Adapter training measurements (PM-4)

Produced by `.github/workflows/adapter-linux.yml` on GitHub `ubuntu-latest` runners: 4 threads, 16 GB RAM, the CPU varies by run and is in each `*-machine.txt`. The design asks for a 4-core, 5.8 GB machine; this is not that machine, so wall times are indicative and peak RSS is the figure that carries over. The timing runs start by hand (`workflow_dispatch`); pull requests run the tests, the untrained export and its gate.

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


## Third run (`third/`, run 49864793945, commit 2f0ed83, one runner per mode)

After the review: training, export, quantisation and each scoring pass run in their own process; the parity check uses both floor sets (206 pairs) at 512 tokens; the int8 model (8-bit weights in blocks of 32) ships only when it passes, otherwise the fp32 model ships. The labels now carry the posterior target. Each mode ran on its own runner, so wall times are not comparable across modes: the CPU is in each `*-machine.txt`.

| Mode | CPU | Training wall time | Largest stage peak (which) | int8 Spearman / largest gap | Ships | Swaps (champion 101) | Human (champion 94) |
| --- | --- | --- | --- | --- | --- | --- | --- |
| untrained export | Xeon Platinum 8573C | not trained | 1.65 GB (export) | 0.9993 / 0.065 | fp32 | 101 | 93 |
| head | EPYC 9V74 | 495 s | 1.66 GB (export) | 0.9990 / 0.045 | fp32 | 104 | 94 |
| BitFit | EPYC 9V45 | 2689 s | 1.65 GB (export) | 0.9993 / 0.020 | int8 | 103 | 94 |
| LoRA | EPYC 7763 | 3603 s | 1.75 GB (training) | 0.9989 / 0.034 | fp32 | 102 | 94 |

- **Every stage of every mode stays within the 2.0 GB budget**; the largest is LoRA training at 1.75 GB. Before the split, one process reached 2.45 GB.
- **P-B9 parity holds for what ships**: an fp32 model is exact, and the one int8 model that shipped (BitFit) passed at 0.020.
- **Wall time**: all three modes finish within about an hour on 4 threads, which fits an overnight window. The same work ran about twice as slowly on an EPYC 7763 as on the faster runners (a cancelled run, 49836430678, took 3661 s for BitFit there), so these are not timings of the 5.8 GB laptop the design names.
- **The untrained fp32 export scores 93 of 100 on the human set**, one below the shipped int8 checker's 94, so it fails the G2 ratchet. The shipped checker's 94 is from its int8 file; the fp32 file of the same model scores 93 here.
- **int8 results depend on the CPU**: on an EPYC 7763, which has no VNNI instructions (`parity/fourth/`), dynamic QInt8 per channel is 0.977 from fp32 instead of 0.200, the shipped int8 checker 0.305 instead of 0.326, and block-wise int8 0.059 and 0.036 instead of 0.065 and 0.026. A pass on the training machine is not a pass on every serving machine.

## INT8 parity studies (`parity/`)

`lumen-lab learn parity-study` exports the untrained base once and measures the largest fp32 to int8 gap of the "supported" probability at 512 tokens, the serving length. Recipes are compared on the swaps set (106 pairs, selection), and the chosen ones are checked on the adjudicated set (100 pairs, confirmation), so the choice is not fitted on the set that confirms it. The same job records the gap of the shipped int8 checker (Xenova `model_quantized.onnx`) against its own fp32 file.

| Study | Run, commit | What it tried |
| --- | --- | --- |
| `parity/first/` | 49824115947, e44adf4 | dynamic QInt8 per channel; with reduce-range; MatMul only; one projection group at a time; greedy fp32 groups |
| `parity/second/` | 49826878712, afcee58 | as first, plus every layer unit ranked by its own effect and kept in fp32 in that order |
| `parity/third/` | 49834371373, 7b0d4a2 | 8-bit weights in blocks of 32 or 128 (`MatMulNBits`) with int8 or fp32 compute |
| `parity/fourth/` | 49864793945, 2f0ed83 | all of the above with the searches, on an EPYC 7763 without VNNI; the job's last line failed after the report was written |

| Recipe | Swaps gap | Adjudicated gap | Seconds per 100 pairs, int8 / fp32 |
| --- | --- | --- | --- |
| shipped int8 checker vs its fp32 | 0.326 | not run | not timed |
| dynamic QInt8 per channel (the design's recipe) | 0.200 | 0.183 | 6.5 / 10.1 |
| same, reduce-range | 0.243 | not run | about 6.6 / 10 |
| greedy: V, FFN in, FFN out, K kept fp32 | 0.020 | not run | about fp32 |
| ranked layer units: passes only with all 72 MatMul units fp32 | 0.009 | 0.004 | 7.6 / 7.3 |
| block-wise int8 weights, block 32, int8 compute | 0.065 | 0.026 | 9.5 / 10.1 |
| block-wise int8 weights, block 32, fp32 compute | 0.030 | 0.021 | 11.7 / 10.1 |
| block-wise int8 weights, block 128, int8 compute | 0.065 | 0.057 | 8.4 / 10.1 |

- Our fp32 export matches the shipped fp32 checker to 1e-6, so the gaps come from quantisation, not from the export.
- In the ranked search the gap does not fall as units are kept in fp32: it moves between 0.09 and 0.39 and only drops below 0.03 at the last step, when every MatMul is fp32.
- No recipe tried holds P-B9 (largest gap at most 0.03) on both sets and runs faster than fp32. The export therefore checks block-wise int8 with int8 compute on both sets (206 pairs) and ships it only when it passes; otherwise it ships the fp32 model. Times are from one runner and indicative.
- Each stage on its own peaks below 2.0 GB on this runner: export 1.67 GB, dynamic quantisation 1.60 GB, scoring 0.71 GB (`peak_rss_bytes` in the study files).
