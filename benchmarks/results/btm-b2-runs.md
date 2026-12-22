# B2 distillation probe

Research checkpoints only; none ships. Small, base and ModernBERT-base students, two seeds each, scored on the AggreFact dev split: the supported cut is fitted on dev-A and every number below is from the 3,835 dev-B claims. Runs 49271871658, 49386897666 and 49417914727, logged in `benchmarks/aggrefact/reads.jsonl`. B2's large arms have not run, so B2's size ceiling is still open; the B4 teacher below is a different run.

Teacher check: Decido-1 scored 80.5 on 300 dev claims, 95% interval 73.58 to 86.51, which contains 78.5 ([btm-b2-teacher-check.json](btm-b2-teacher-check.json)).

## Keep rule P-B2

| group | dev-B average balanced accuracy | AUROC |
| --- | ---: | ---: |
| g-base | 68.28 | 0.7341 |
| g-base-f3 | 68.53 | 0.7410 |
| g-base-f6 | 68.41 | 0.7450 |
| g-modernbert | 67.26 | 0.7314 |
| g-small | 68.14 | 0.7360 |
| t-base | 68.95 | 0.7605 |
| t-modernbert | 67.43 | 0.7503 |
| t-small | 67.47 | 0.7448 |

Arm T minus arm G, two-seed means, paired interval:

| size | points | 95% interval |
| --- | ---: | ---: |
| small | -0.67 | -1.94 to +0.55 |
| base | +0.67 | -0.86 to +2.17 |
| modernbert | +0.18 | -1.31 to +1.72 |

- **Recipe for B4:** neither arm beats the other by 1.0 point at base size, so P-B2 picks a mix. It applies to research models only; shipped models use arm G, by the owner's decision.
- **Noise tolerance for B3:** 6%. With 3% of arm G's labels flipped the loss was -0.24 points (a small gain; interval -1.09 to +0.60), and with 6% it was -0.13 (-1.08 to +0.83), both under 0.5. The flips cost nothing measurable, but the intervals reach past 0.5 points and two seeds of one setup differ by up to 1.4, so two seeds cannot resolve a 0.5-point loss. The rule reads the point loss, so the 6% row applies.
- **Warning threshold:** the best base run is 69.61, above 68.0.
- **Hypothesis:** not met. It expected 70.6 at base size; arm T base is 68.95 and arm G base 68.28, and arm T's lead is inside its interval.

## Runs

| run | dev-B average balanced accuracy | AUROC | supported cut | INT8 Spearman | INT8 largest gap |
| --- | ---: | ---: | ---: | ---: | ---: |
| btm-g-base-f3-s0 | 68.92 | 0.7409 | 0.7264 | 0.9936 | 0.260 |
| btm-g-base-f3-s1 | 68.13 | 0.7410 | 0.6968 | 0.9932 | 0.400 |
| btm-g-base-f6-s0 | 68.65 | 0.7461 | 0.6946 | 0.9924 | 0.276 |
| btm-g-base-f6-s1 | 68.18 | 0.7440 | 0.6740 | 0.9936 | 0.251 |
| btm-g-base-s0 | 68.60 | 0.7332 | 0.6637 | 0.9927 | 0.183 |
| btm-g-base-s1 | 67.96 | 0.7349 | 0.5649 | 0.9954 | 0.229 |
| btm-g-modernbert-s0 | 66.67 | 0.7227 | 0.7704 | 0.9988 | 0.213 |
| btm-g-modernbert-s1 | 67.85 | 0.7400 | 0.6616 | 0.9985 | 0.051 |
| btm-g-small-s0 | 68.41 | 0.7405 | 0.7263 | 0.9970 | 0.181 |
| btm-g-small-s1 | 67.88 | 0.7316 | 0.6995 | 0.9976 | 0.180 |
| btm-t-base-s0 | 69.61 | 0.7633 | 0.4213 | 0.9955 | 0.412 |
| btm-t-base-s1 | 68.29 | 0.7576 | 0.4699 | 0.9944 | 0.237 |
| btm-t-modernbert-s0 | 66.72 | 0.7478 | 0.4283 | 0.9987 | 0.106 |
| btm-t-modernbert-s1 | 68.15 | 0.7529 | 0.5099 | 0.9990 | 0.111 |
| btm-t-small-s0 | 68.07 | 0.7466 | 0.3049 | 0.9981 | 0.109 |
| btm-t-small-s1 | 66.88 | 0.7430 | 0.2404 | 0.9983 | 0.164 |

INT8 parity is on 136 validation pairs. Every run meets P-B9's Spearman floor of 0.99; the largest gap runs from 0.051 to 0.412, so P-B9's limit of 0.03 is not met and the export needs work before a tier ships.

Floor checks of the first arm G checkpoints: [btm-b2-floors.md](btm-b2-floors.md). Kaggle GPU quota used by 2026-12-15: 25.11 of 30 hours for the week, all stages together.

## B4 teacher and noise seeds

Status on 2026-12-20, read from the Kaggle logs and output; nothing below has been scored. Data, seed 0 for both mixes: the teacher (arm B4) trains on SNLI, MultiNLI, VitaminC, Open-Jev without WANLI and `customer-control`, and all the redesigned B3 items with gold labels, 320,806 pairs. The noise-seed runs (arm G) train on the same sources with only the positive, swap and negation B3 items, 314,518 pairs.

| run | kernel | state |
| --- | --- | --- |
| `btm-b4-teacher-s0` (`deberta-v3-large`) | `lumen-btm-b4-teacher`, `-r2`, `-r3`, then `-r4` | finished in `-r4`; paused at 18,755 after `-r2` and at 23,191 in `-r3` |
| `btm-g-base-s2`, `btm-g-base-s3` | `lumen-btm-b4-teacher` | finished |
| `btm-g-base-f3-s2` | `lumen-btm-b4-teacher-r2` | finished |
| `btm-g-base-f3-s3` | `lumen-btm-b4-teacher-r2`, then `-r3` | finished in `-r3`; paused at step 5,093 of 12,642 after `-r2` |
| `btm-g-base-f6-s2`, `btm-g-base-f6-s3` | `lumen-btm-b4-teacher-r3` | finished, from step 0 |

The two paused states were saved without the random state, so dropout after the resume differs from an uninterrupted run; data order, optimiser, schedule and gradient scaler are restored, and the plan hash must match. No hash of either state was recorded when it was saved. The first hashes are the ones `-r3` printed when it loaded them, and in both runs the plan hash stored in the state matched the rebuilt plan:

| run | state SHA-256 | plan hash | resumed at |
| --- | --- | --- | --- |
| `btm-b4-teacher-s0` | `a21407a9325005eca37b5adf7bb15c99ebbf623f3745abb28efa980838fb4012` | `9ea303ba4ef3c77b095fbcfeb6dfb0a9772834dc6912515fa1bce9fdb5c01578` | 18,755 of 23,590 |
| `btm-g-base-f3-s3` | `27eecab6ed88a70b1ff3c09de98848adebf3179b90418efcf6f2826583a9dc11` | `327cdb7bdacc819d1aa188c5528cae4e0b4b650a66ee91cccf974342d464ce20` | 5,093 of 12,642 |

Loss check on the teacher's resume, batches scored without dropout beside the loss logged in training: step 16000 0.060 (0.035), step 17000 0.004 (0.010), step 18000 0.297 (0.401). It is printed only; no pass rule was preregistered for it.

### What `-r3` lost, and the recovery in `-r4`

Kernel `-r3` ended COMPLETE on 2026-12-20, but the teacher's final weights were lost.

- **Proven, from the log and the output list:** the teacher resumed at step 18,755, saved its state at step 23,191 and logged step 23,500 of 23,590. At 5,015 s its weights were written and read back (394 of 394), so training had ended and the export had begun. It then printed nothing: no parity line, no `done`, no `failed`. The output holds one `state.pt`, the teacher's, at step 23,191 with the plan hash above, and no other teacher file. The weights had been written only under `/tmp`, and `run()` did not read the workers' exit codes, so the kernel passed.
- **Likely, not proven:** the system killed the process for memory during the ONNX export or the INT8 step, while a noise-seed job trained on the same machine. No exit code or memory figure was recorded.
- **Rehearsal:** a CPU kernel with the same image (`lumen-btm-export-rehearsal`, no GPU hours) ran both exports on an untrained `deberta-v3-large`, alone on a 31.3 GB machine. Both finished with the same parity numbers. The old code peaked at 10.1 GB in one process and the new code at 7.7 GB. This shows only that the old export completes when it starts from a small process with nothing beside it. In the rehearsal, the process held 2.8 GB just before the new code saved the weights, and the old export started from a process of 2.6 GB, while the training process in `-r4` held 15.9 GB (peak 16.9 GB) just before saving its weights, and in `-r3` a noise-seed job trained beside the teacher on the same 31.3 GB machine. So the rehearsal neither confirms nor rules out memory as the cause; the cause stays open.
- **Fix:** the FP32 weights and tokenizer reach the kernel's output, read back and hashed, before the export starts; training and export are separate processes; a killed process or worker fails the kernel and names the job; `state.pt` goes only after every file verifies.

INT8 parity of the teacher and the six noise seeds, 136 validation pairs, as printed by the kernels:

| run | kernel | Spearman | largest gap | mean gap |
| --- | --- | ---: | ---: | ---: |
| `btm-b4-teacher-s0` | `-r4` | 0.99919 | 0.1786 | 0.0044 |
| `btm-g-base-s2` | `lumen-btm-b4-teacher` | 0.98858 | 0.2396 | 0.0201 |
| `btm-g-base-s3` | `lumen-btm-b4-teacher` | 0.98840 | 0.4516 | 0.0196 |
| `btm-g-base-f3-s2` | `-r2` | 0.99310 | 0.1920 | 0.0137 |
| `btm-g-base-f3-s3` | `-r3` | 0.98883 | 0.4384 | 0.0176 |
| `btm-g-base-f6-s2` | `-r3` | 0.99299 | 0.2298 | 0.0153 |
| `btm-g-base-f6-s3` | `-r3` | 0.99445 | 0.1586 | 0.0137 |

### The teacher's last steps in `-r4`

`-r4` was pushed once from `8804dff`'s code, with only `-r3` and `lumen-btm-b3-generate` attached, and ran the teacher alone. Its log and output show:

- It loaded the `-r3` state at step 23,191, SHA-256 `254283d6e28356b262c3b97f54d15b453666faefa16db7889c8b7a1404fbb8db`. The plan hash stored in it equals the rebuilt plan, `9ea303ba4ef3c77b095fbcfeb6dfb0a9772834dc6912515fa1bce9fdb5c01578`, and the random state was restored, since `-r3` saved it.
- It trained to the end, 23,590 steps (last logged line step 23,500, then validation accuracy 0.9323, `done`, outcome `finished`). No process was killed for memory; the peak was 17.5 GB of 31.3 GB.
- Loss check, same batches, without dropout, on the step-23,191 weights: step 16000 0.116 (logged 0.035), 17000 0.004 (0.010), 18000 0.221 (0.401). The values differ from `-r3`'s because the weights are later ones. Printed only.
- Output `btm-b4-teacher-s0/`, all files present and matching their recorded hashes when fetched with `fetch_checkpoint.py --fp32` on 2026-12-20, with no `state.pt` and no `.failed` file:

| file | bytes | SHA-256 |
| --- | ---: | --- |
| `model.onnx` (INT8) | 944,592,178 | `b5e590559c9b5b44d69085b110a2ce8a5774bfc93bea6609043cccd693acf80a` |
| `fp32/model.onnx` | 1,742,076,328 | `e88464ce814610f2b88ed59986b449fc5c72ea057e083de7e759ab40c72238ea` |
| `fp32/model.safetensors` | 1,740,304,440 | `f425395a533ebb20878ac96599364cfdf137f84d978c7b60d88c1fb5b180d3c5` |
| `fp32/config.json` | 927 | `981c0d8cf81d2f4e510a4c48e20c60861f72eca9c9a0ec864b2953c2c05d78d2` |

`train.json` copies the job as planned, so its `"finished": false` means the job was not finished before this kernel; the code now lists the teacher as finished, so no later push retrains it from `-r3`'s step-23,191 state; the outcome line in the log and the parity record mark the finished run. The `size` column of `kaggle kernels files` is not the file size (it shows 877 to 918 for every file); the byte counts above are from the downloaded files.

## C2: the teacher's dev-B read (2026-12-21)

Measured, under the rules fixed beforehand in [btm-c2-protocol.md](btm-c2-protocol.md). One dev read, aggrefact run 50700329918, engine `lumen@c81c265`, logged in `benchmarks/aggrefact/reads.jsonl`. Every one of the 9,585 dev claims was scored with no error for each of the seven checkpoints, so the 3,835 dev-B claims match B2's. Scores: [btm-c2-teacher.json](btm-c2-teacher.json); the teacher's per-claim scores: [btm-c2-teacher-items.jsonl](btm-c2-teacher-items.jsonl).

**Result: the teacher misses the preregistered bar.** Supported cut fitted on dev-A: 0.633825.

| bar (P-B4 and the 2026-12-14 addendum) | needed | measured (`score_b2.py`) | recomputed (`recompute_c2.py`) | |
| --- | ---: | ---: | ---: | --- |
| dev-B average balanced accuracy | at least 74.0 | 70.26 | 70.2587 | miss |
| dev-B AUROC | at least 0.812 | 0.7382 | 0.738221 | miss |
| swaps at the dev-A cut | at least 101 of 106 | not measured | | open |
| human labels at the dev-A cut | at least 94 of 100 | not measured | | open |

- The floors were not run: the laptop had 603 MB of 5.8 GB free, and the teacher peaks at 1.8 GB (B1). They cannot turn the miss into a pass. P-B4's RAGTruth risk floor is not measured in C2 either.
- On the same 3,835 dev-B claims, the teacher is 1.88 points above arm G's four-seed base mean (68.38). The preregistration's reference points (shipped default 65.8, HHEM-2.1-Open 69.5, MiniCheck-RoBERTa-L 70.6) come from run 47918351704 over all 9,585 dev claims with margins replayed (`aggrefact-2026-12-08-checkers-dev.md`), not from dev-B at a dev-A cut, so they are not a paired comparison with the teacher.
- Kept and caught per subset at the cut (percent of supported claims called supported, and of unsupported claims caught): AggreFact-CNN 72.3 / 38.9, AggreFact-XSum 73.9 / 75.3, ClaimVerify 82.6 / 59.4, ExpertQA 43.7 / 61.0, FactCheck-GPT 54.1 / 92.9, Lfqa 79.9 / 87.6, RAGTruth 77.3 / 65.1, Reveal 87.1 / 90.2, TofuEval-MediaS 86.4 / 43.4, TofuEval-MeetB 86.4 / 52.9, Wice 48.9 / 86.3.

**Four-seed noise tolerance (addendum of 2026-12-15).** Mean dev-B balanced accuracy of seeds 0 to 3, each at its own dev-A cut:

| flip rate | seeds 0, 1, 2, 3 | mean | loss against 0% |
| --- | --- | ---: | ---: |
| 0% | 68.60, 67.96, 68.64, 68.30 | 68.38 | |
| 3% | 68.92, 68.13, 68.97, 68.76 | 68.70 | -0.32 |
| 6% | 68.65, 68.18, 69.47, 69.29 | 68.90 | -0.52 |

Both losses are under 0.5 points (both are gains), so the four-seed tolerance is 6%. The binding tolerance is the lower of the two-seed and four-seed figures, 6%. That is above 4.52%, so P-B3 still passes.

**What the rule says next.** The teacher may not be distilled, so C3 does not start. B3's one redesign is spent. B4's one second data round is allowed only if an audit of 100 sampled teacher errors puts at least 40% of them in one family. After that round, the teacher is retrained once. A second miss stops the track and goes to the owner. None of this has started.

## C2b: the pilot gate (2026-12-22)

Measured, under the rules fixed beforehand in [the C2b preregistration](../../docs/prereg/2026-12-21-c2b-teacher-retry.md). Two `deberta-v3-base` seeds with the three-way head, scored on the C2b fit set in aggrefact run 50947666551, engine `lumen@c81c265`, workflow and scoring code at `2b1208907c657798acff1e899efd6065c0528de1`. Scores: [btm-c2b-pilot.json](btm-c2b-pilot.json); per-claim scores: [btm-c2b-pilot-items.jsonl](btm-c2b-pilot-items.jsonl).

**Result: the pilot misses the gate, so C2b stops with no candidate.** The large three-way teacher is not trained and the C2b measure set is not read.

| macro AUROC on old dev-B, 3,835 claims | value |
| --- | ---: |
| `btm-c2b-base-s0` | 0.7337 |
| `btm-c2b-base-s1` | 0.7306 |
| mean of the two seeds | 0.7321 |
| gate | at least 0.7441 |
| distance to the gate | -0.0120 |
| arm G base, mean of four seeds | 0.7341 |

- The two-seed mean is 0.0020 below arm G base. The preregistration sets no interval for this gate, so none is given, and the pilot does not show that the three-way head is worse. It shows that the head did not bring the 0.010 asked for.
- Balanced accuracy, not part of the gate: 68.09 and 68.07, mean 68.08, each at its own cut fitted on the fit set (0.466328 and 0.721192). Arm G base has 68.38 at cuts fitted on dev-A. The two fit sets differ, so this is not a like-for-like comparison.
- Every one of the 8,035 fit claims was scored once for each seed, with no error, and no measure-set claim was scored. All 88 shards carry the same engine, workflow commit, dataset revision and settings, and one checkpoint hash per seed: `81e93a8f0dfe1a351ec0ea59bcccf4b9f79edef4b224d79037bebc3f212fac23` for seed 0 and `ff0a123276ce6256ed96658307d04ea16ea0e71a7a650a074a4d464a011f7d42` for seed 1.
- One of the 88 scoring jobs was rerun: RAGTruth, seed 0, chunk 1. Its checkpoint download from Kaggle failed and its scoring step was skipped, so no score existed before the rerun. Attempt 1 ended with 90 jobs successful, 2 skipped (`premises`, `premises-plan`) and 2 failed (that job and `report`). Attempt 2 was started with `gh run rerun 50947666551 --failed`, which reruns only the failed jobs. The rerun shard has the same versions and settings as its three neighbours.
- A second calculation, done separately and without sight of the first, gives the same values: 0.733657, 0.730580 and mean 0.732119. It also found the data complete.
- Command, run once from a checkout of `2b12089`, with the run's shards in `shards`: `python benchmarks/train/btm/score_b2.py --shards shards --out btm-c2b-pilot.json --sets benchmarks/results/btm-c2b-sets.json --hold old-dev-b`. The committed file adds the run id. The training code for the three-way head and the `--sets` option are at that commit on `claude/btm-c2b`, not on main.

**What the rule says next.** The C2 track stops and goes back to the owner. There is no further attempt on this measure set, and C3 does not start.
