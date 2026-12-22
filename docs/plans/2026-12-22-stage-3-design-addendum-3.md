# Stage 3 design, addendum 3: a time rule for `ettin-68m` with `blocks`

2026-12-22. Written after the quality result and before any timing under this rule. The owner approved a new test of this one build on 2026-12-22. The orchestrator agreed to the first version (`bb6504a`) on condition that the thread rule changed as below. The change was made before any timing.

Status: waiting for the timing. A first start at `8ea80a9` was stopped while it waited for a quiet machine. No pass had started, so it used no attempt and gave no figure. The program now loads the model code, the documents and the spans only after the quiet check, because the waiting processes held about 1 GB themselves. No rule changed. After a review, and still before any timing, the program also checks the software versions, the tokenizer and the labels, and writes to one fixed folder.

## Why a new rule

[Addendum 2](2026-12-22-stage-3-design-addendum-2.md) selected no tagger. The limit was 400 ms per 1,000 characters at p95 "on a CI runner", without naming a processor, and CI gives a different processor from run to run. This build was timed twice, with the same file:

| Run | Processor | VNNI | p95, ms per 1,000 characters | Limit 400 |
|---|---|---|---|---|
| 50991026899, the run that counts | AMD EPYC 7763 | no | 490.6 | missed |
| 50998713395, the repeat | Intel Xeon 6975P-C | yes | 206.7 | met |

This rule changes a check after its results are known. Both timings and the failure in addendum 2 stay published beside the new result, whatever it is.

## Quality, already measured

Under the [quality plan](2026-12-22-stage-3-ettin-quality-plan.md) the build reaches a primary recall of 0.978 on validation, with precision 0.994 on G and 0.918 on TAB. That passes. Names are at 0.838 and non-English values at 0.675, below `openmed-small` (0.965 and 0.893). The figures are in [the results](../../benchmarks/results/pii/tagger/README.md).

## The reference machine

**The project's laptop: AMD Ryzen 7 5700U, 8 cores, 16 threads, no VNNI, 5.8 GB RAM, Windows 11.**

- It is already written down as the floor. The [hardware tiers design](../design/self-learning-hardware-tiers.md) says "the 5.8 GB, 4-CPU laptop is the floor" and that "the 5.8 GB laptop is `lite` by detection". Every feature must work well there.
- It stands for the people who run Lumen on their own computer. The two processors above are server parts.
- Earlier latency figures of the project come from it, such as the [idle verifier latency](../../benchmarks/results/verifier-latency-idle.md).
- No time of any tagger on it was found in the repository or the session notes. It has no VNNI, like the processor on which the build failed, so it is not picked for a feature known to help.

The laptop is not an exact copy of the floor. The floor is written as 4 CPUs, and this laptop has 8 cores and 16 threads. The thread rule below keeps the test close to the CI runs. The system differs too: Windows here, Linux in both runs above. So a different result cannot be put down to the processor alone.

Rejected: either server processor, because its result is known; "a CI runner", because it names no processor.

The preregistration of the hardware tiers says that Linux is the record and a local Windows run is never quoted. That rule covers its own experiment, which compares accuracy between tiers. Here the processor is the subject, so the run must be on that processor. The result is quoted with the machine and system named.

## What is fixed

| Item | Value |
|---|---|
| Limit | p95 of 400 ms per 1,000 characters, unchanged |
| Build | `model.onnx` with SHA-256 `4d37d061c91fd7584187dea30a023dbeb1f28d00d9460a7a10dfe16a38be629e`, from the artifact `taggers` of run 50991026899, not built again |
| Other model files | `tokenizer.json` with SHA-256 `c7a995f78d60cc3c253902f4b5becfe2f9d0b44f78e6e2f81a343a0cb71789e6` and `config.json`, which holds the labels, with `7706ce97e86e93bba7718591de4d2fc9e78cfcbc72eb98ddfdbce83fcf638150` |
| Documents | the same 1,654 validation documents, checked by fingerprint against the counted run |
| Figure of one pass | for each document, time divided by characters; then the 95th percentile, computed as before |
| Software | ONNX Runtime 1.32.0 and `tokenizers` 0.23.3 from `uv.lock`, CPU provider; the program refuses other versions |
| Threads | 2 for ONNX Runtime |
| Output folder | `benchmarks/results/pii/tagger/ettin-timing`, and no other |
| Program | `python/lumen_lab/pii/tagger_timing.py` at the last commit before the timing, which is named beside the result |

**Threads.** Two, as in the counted run, so that the processor and its system are what changes. The script of run 50991026899 set no number. ONNX Runtime then uses one thread per [physical core](https://onnxruntime.ai/docs/performance/tune-performance/threading.html). The run recorded 4 logical CPUs and not the number of physical cores. Two is the likely number, because the EPYC 7763 runs two threads per core, but the log does not prove it. Where it cannot be proved, the rule is two. Two is also what Lumen gives ONNX Runtime on a 4-CPU machine (`CpuBudget::split(4)` in `crates/lumen-models/src/cpu.rs`). One detail differs: with a number set, the runtime does not pin its threads to cores.

**Load.** Before each pass the program watches the machine for 60 seconds. It starts only when other programs use at most 10% of the processor, at least 1,000 MB of memory is free, the laptop is on mains power, and no `cargo`, `rustc`, linker or Docker is running. It waits up to 30 minutes for this, and otherwise stops without starting a pass. A run that was stopped can continue later; the passes already started still count. The power plan stays as it is, Balanced. The program keeps the laptop awake.

**Repeats.** Three valid passes, each in a new process, with one warm-up sentence that is not timed. A pass is valid when other programs used at most 10% of the processor on average during it and the laptop was still on mains power at its end. The program decides this before it computes or saves a time, and it shows no time while it runs. All documents are used in each pass, so a pass takes many minutes; a sample would not be the same figure as before.

**Result.** The median of the three p95 values, not rounded. A median of 400 ms or less meets the limit. More than 400 ms is a miss.

**One extra pass at 5 threads.** Five is what Lumen gives ONNX Runtime on this laptop by default. After the result is saved, the program makes one valid pass with 5 threads, in at most two attempts and under the same conditions. It is reported beside the result. It cannot select the build and cannot turn a miss into a pass.

**Crashes and void passes.** A pass that stops before it gives figures, or that is void, is replaced by a new one. All are counted and published, and void passes keep their files. After six started passes without three valid ones there is no result. That is reported as no result, not as a pass, and the build stays unselected. The machine is not changed for another, and there is no second run after a result. The program writes to the one output folder and refuses any other, so the count of started passes cannot begin again. It runs in one checkout only, and everything in the folder is committed, including the marker of every started pass.

## Checks that do not change

Size up to 200 MB, peak memory up to 700 MB, the int8 file giving the same spans as the 32-bit model on the five fixed sentences, and the 32-bit export reproducing the upstream model. The file is the same, so the results of run 50991026899 stand: 74.4 MB, 254 MB, no difference, reproduced. The program also counts the documents whose spans at 0.80 differ from that run. This count is reported and has no part in the rule.

## What follows

- **Pass.** `ettin-68m` with `blocks` is the selected tagger. Building it into the engine is a later task, and the conditions of design section 10 stay in force for the Rust engine with this model.
- **Miss.** Addendum 2 stands: no tagger, rules only. Any later use of this model needs the owner's decision.
