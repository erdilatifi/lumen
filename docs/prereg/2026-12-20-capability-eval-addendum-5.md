# Capability evaluation, addendum 5

Dated 2026-12-20, finished 2026-12-21. Written and committed before any scored rerun. It follows addendum 4 and covers the three rival shards that were at or past the memory cap: `hhem`, `setfit` and `alignscore`.

It changes how HHEM computes attention on long input and how SetFit holds its training pairs. AlignScore is not changed. It changes no hypothesis, endpoint, data, rival, model, precision, truncation, training recipe, configuration, grid, seed, metric, margin, threshold, statistic, selection rule, pass rule, safety rule, item count, job timeout or rival timeout. The cap stays 5,800 MB, no swap and 4 CPUs. The failure rules of addendum 4 are unchanged and apply to the rivals exactly as to Lumen.

**What was read of run 50629629329.** The measurements below used synthetic text and discarded every prediction. From the scored run itself, exactly this was read for this addendum, by the builder who started it:

- from GitHub's job list: each job's name, conclusion, start and end time, and the names and sizes of its artifacts;
- from each results file, by a script that printed nothing else: the file name and `provenance.peak_rss_mb`, `provenance.wall_seconds` and `provenance.stage_seconds`;
- from the notes of the earlier fix and its review: that `hhem` and `setfit` ended with exit 143 in the rival stage with 0 of 4,041 items done, after about 9 minutes and 23 seconds.

The results files were downloaded whole, so their other fields were on disk and were parsed by that script. None of them was printed or looked at: no prediction, score, floor count, label count, comparison, interval or check outcome. The files were not used for anything else. The builder who finished this addendum read nothing of that run. It read this addendum's draft, the job logs of the `capeval-memory` runs and of the probe runs named below, all on synthetic text, and the committed character counts of the dev rows. When results are committed, the files of run 50629629329 keep the suffix `-first`, as addendum 4 says.

## E1. How memory and time were measured

`lumen-lab capeval memory-fit --shard <rival>` runs a shard's own code under the same `capped.sh`, at full size: 4,041 items to score and, for SetFit, the trusted labels of the same simulation. It prints items done, peak memory, time and OOM kills, and writes no result file and no line in the reads ledger. The rival keeps its preregistered 5-hour limit.

- **Inputs.** Synthetic text. Every document and claim has exactly the character count recorded for that dev row in the committed shards, up to 139,054 characters. The two floor sets are used as committed.
- **Token lengths.** The synthetic text is denser than real English, so the test errs on the heavy side. Characters per token, the premises of the floor sets against the synthetic text: 3.53 and 2.86 (FLAN-T5, HHEM), 3.69 and 3.31 (RoBERTa, AlignScore), 3.94 and 3.19 (MiniLM, SetFit). The token counts of the dev rows themselves were not measured.
- **Peak.** "Held" is the cgroup's memory without the file cache, sampled ten times a second. The kernel gives file cache back before it kills, so a cgroup peak at the cap is not by itself a sign of a shard that does not fit.
- **Runner.** GitHub's `ubuntu-latest`: 4 vCPUs of an AMD EPYC 9V74, which are 2 cores with 2 threads each. PyTorch uses 2 threads there by default, for every rival and for Lumen's training alike. This addendum does not change that.

## E2. What was found

Before any change, run 50658346903 at commit d111f86:

| Shard | Items done | Held peak | Result |
| --- | --- | --- | --- |
| `hhem` | 501 of 4,041 | 5,800 MB | its worker was OOM-killed after 13 minutes |
| `setfit` | 0 of 4,041 | 5,645 MB | its worker was OOM-killed after 25 seconds |
| `alignscore` | 3,202 of 4,041 | 3,313 MB | no OOM kill; stopped at its 5-hour limit |

Both kills name the rival's own Python process, with 5,688 MB and 5,505 MB of anonymous memory. As in `capped.sh`, MB means 2^20 bytes here. The harness shares the cap and held about 200 MB. The timing and the stage match the two shards of run 50629629329, so an OOM kill is the likely cause there as well; their own logs still do not prove it.

After the memory change, run 50659857719 at commit 7e83454:

| Shard | Done at the 5-hour limit | Held peak | OOM kills |
| --- | --- | --- | --- |
| `hhem` | 824 of 4,041 items | 2,764 MB | 0 |
| `setfit` | 2,635 of 10,418 training steps, before any item is scored | 4,921 MB | 0 |
| `alignscore` (unchanged) | all 4,041 items, in 4 hours 43 minutes | 3,173 MB | 0 |

The memory change works for both rivals, and their shards now stop at the time limit instead.

- **HHEM.** The time goes to attention on the long documents. With L the item's token count, estimated as its characters divided by 2.86 (3.53 for the floor sets), the elapsed time at 77 progress points fits 1.43 µs × the running sum of L² with R² = 0.9997. Over all 4,041 items that predicts 10.8 hours. HHEM's attention was therefore made faster as well (E3).
- **SetFit.** Its training took about 6.8 seconds a step in this run and 3.8 seconds in the run below, and every step has the same size, so its 10,418 steps need 11 to 20 hours: two to four times its limit. No change that keeps its training bit for bit the same can close that gap. SetFit is left as it is. It will be `not run (budget)` at its 5-hour limit, by the rule that applies to every job.
- **AlignScore.** It fits the cap, holding at most 3,313 MB. Its time is close to the limit: the same code finished in 4 hours 43 minutes in one run and had 3,202 items done at 5 hours in another. The real dev text should have fewer tokens per character than the synthetic text (E1), so the scored run may take less time, but that was not measured. Nothing is changed; if it passes its limit it is `not run (budget)`.

After the speed change for HHEM, run 50707545247 at commit 039518b, the code of this addendum (later commits change only `lean_check.py` and text):

| Shard | Done | Time | Held peak | Cgroup peak, with file cache | OOM kills |
| --- | --- | --- | --- | --- | --- |
| `hhem` | all 4,041 items | 2 hours 59 minutes | 2,724 MB | 3,218 MB | 0 |
| `setfit` (memory change only) | 4,731 of 10,418 training steps at its 5-hour limit, no item scored | 5 hours | 4,942 MB | 5,800 MB | 0 |
| `alignscore` (unchanged) | all 4,041 items | 1 hour 23 minutes | 3,238 MB | 5,747 MB | 0 |

On the probe branch `probe/hhem-speed` (run 50705747818), one attention layer of HHEM took 55.5 s before and 12.7 s after at 16,384 tokens, 13.5 s and 3.2 s at 8,192, with the same output. The 10.8 hours predicted before, divided by about 4.3, give 2.5 hours; the run took 3 hours, with its inputs and the short items. AlignScore's three runs of the same code took 1 hour 23 minutes, 4 hours 43 minutes and more than 5 hours: the time of one runner differs from another's by that much. Its scored time is therefore not known in advance, and the 5-hour rule decides it, as for every job.

## E3. What changed

- **HHEM.** The model reads the whole document, as before. Its attention builds tables of length × length × 12 heads, about 50 GB each for the longest document. When length × length is above 2^22 (more than 2,048 tokens), `benchmarks/capeval/lean.py` computes the same attention in blocks of rows and keeps only the output. Shorter items take the original code path. A block reuses two buffers instead of allocating new ones. T5's position bias depends only on the distance between two tokens, and beyond a fixed distance on each side it is one constant per head (the code reads that distance from the model's own buckets: 91 tokens for HHEM). Those two constants enter through one extra column of the query–key product, and the varying bias is added only to the band of keys near each row. The softmax and the weighted sum are PyTorch's own.
- **SetFit.** Its sampler kept every pair of training texts as an object, and its trainer then held a full copy of both texts for each of the 40 pairs per label. The harness now draws the same permutation with the same seed, keeps only the pairs that are trained on, in the same order, and reads their texts from a file on disk.
- **AlignScore.** Nothing.

Both changes compute what the rival computes, in less memory or time. Neither changes a rival's input, model, weights, settings or decision rule. Neither is available to Lumen's arm or needed by it: its shards peaked at 2,274 MB.

## E4. Tolerance, and proof that the outputs are the same

The tolerance is fixed here, before the scored run, and is the one the committed check enforces:

- **HHEM.** No score moves by more than 1e-4, no logit by more than 1e-3, and no decision flips at the threshold.
- **SetFit.** Identical, bit for bit: the training pairs, their order and labels, every weight of the body and the head, and every prediction.
- **AlignScore.** Not changed, so its outputs are its own.

`benchmarks/capeval/lean_check.py` runs the pinned rivals with and without the change on a fixed synthetic sample, on every pull request that touches the harness, and fails the job if a bound is passed. The bounds on scores and flips were committed before the first comparison ran, and the bound on logits before logits were first compared. The layer check below is not part of the tolerance, and its bound was changed once after it failed: it first held the absolute gap of one layer to 1e-5, and the unchanged code gave 4.3e-3 (run 50705747818) and 2.6e-3 (run 50707545494, at 039518b), with the score, logit and flip results the same as below. Measured against the layer's largest output that gap is float32 rounding, so at fa3d39c the bound became 1e-4 of that output.

- **HHEM.** Run 50710835925, job 156483096093, at commit fa3d39c:
  - Items in one block (49 to 1,218 tokens, the original path): no difference.
  - The shipped block size against the original code, 2,455 to 4,232 tokens: no difference in any logit.
  - Much smaller blocks than shipped, forced on 85 to 955 tokens: largest score gap 5.4e-7, largest logit gap 2.0e-5, no flip.
  - 11,939 tokens, where the original code was not run, with two block sizes: no difference in any logit.
  - One attention layer against the original layer, 150 to 2,100 tokens, two block sizes, with and without masked keys: largest gap 4.1e-6 of the layer's largest output. The check's own bound here is 1e-4; it guards the code, and the tolerance above is unchanged.
  - Controls: shifting the position buckets by one moves the score past the bound. Four broken copies of the change (the constant region one token too wide, no band bias, the wrong constant on the left, the mask left out of the band) each fail the check (run 50705747818). The review ran them again against the final check, with five more: the constant on the right swapped, the mask left out of the right region, the band bias read one place off, the far distance on the right alone one token short, and the bias table of the wrong layer. All but one fail it (run 50772883844). The survivor shortens only the right-hand far distance by one; HHEM's buckets reach their last value at 91 tokens on both sides, so the larger of the two distances, which the code uses, does not change, and that copy computes the same attention.

- **SetFit.** Run 50710835925, job 156483096230, at commit fa3d39c, as in run 50660097347 at 0501f7d: the training pairs, their order and their labels are equal to SetFit's own in four cases (12 to 400 labels, up to 16,000 pairs). After training, every weight of the body, the head and all predictions are equal. Control: training on other pairs gives other weights.

## E5. Headroom of every shard

Peaks recorded in run 50629629329, in MB, against 5,800. These include file cache.

| Job | Cgroup peak | Headroom |
| --- | --- | --- |
| adapter `alignscore` | 5,800 | 0% |
| adapter `plain_lora` | 3,854 | 34% |
| conformance | 3,376 | 42% |
| adapter `minicheck-roberta` | 2,548 | 56% |
| adapter `lumen-lora`, `lumen-bitfit`, `lumen-head` | 2,275 | 61% |
| labels | 1,749 | 70% |
| adapter `lettucedetect` | 1,712 | 70% |
| memory | 1,383 | 76% |
| recipe, with C19 | 1,299 | 78% |
| adapter `shipped` | 850 | 85% |
| redaction | 412 | 93% |
| calibration-drift | 360 | 94% |
| rerank | 272 | 95% |

AlignScore's peak there is file cache: without it, it held 3,173 and 3,313 MB in the two runs of E2, with no OOM kill.

## E6. Timing

The only preregistered times are the wall time of training in H-G, a secondary metric that supports no claim, and the job budgets. This addendum changes neither. HHEM has no timed metric, and the change only shortens its inference on long documents. SetFit's recorded wall time would include the streamed pairs instead of its own pair list; its training steps are the same. The original code never finished at this size, so there is no earlier time to compare with.
