# Stage 3 tagger: closed list of int8 recipes

2026-12-22. Written before any of these recipes was built or measured. It adds recipes to section 5.1 of the [Stage 3 design](2026-12-22-stage-3-design.md) and changes no check, limit or threshold.

## Why

None of the first four builds passed every check (run 50991026899). `openmed-small` with `blocks` met the size, memory and time limits but gave two spans in the five fixed sentences that differ from the 32-bit model, so it failed.

Run 50998713395, at commit `157267c`, put one part of that model at a time in int8, on the five fixed sentences only:

| Part in int8 | Label changes | Largest score gap | Score of span 19-21 (32-bit: 0.8042) |
|---|---|---|---|
| All 37 matrix products, classifier included | 0 | 0.0389 | 0.8081 |
| Embedding table only | 1 | 0.0413 | 0.7972 |
| Everything | 2 | 0.0478 | 0.7917 |

The embedding table alone moves the span below 0.80; the layers alone do not. The second difference, a new span at 27-37, appears only when both are in int8. The current recipe gives the whole table one scale, so its largest value sets the step for every token. Leaving the table in 32-bit is not possible: it is about 394 MB and the limit is 200 MB.

## Recipes

All four are for `openmed-small` at the pinned revision. Every weight stays in int8. The sizes are estimates.

| Name | Embedding table | Layers | Reason |
|---|---|---|---|
| `rows-blocks` | one scale per token | as `blocks`: blocks of 32, accuracy level 4 | Changes only the part that causes the loss. About 178 MB. |
| `cells-blocks` | one scale per 32 values of each token | as `blocks` | A finer step, in case one scale per token is not enough. About 189 MB. |
| `rows-wide` | one scale per token | blocks of 128, accuracy level 4 | The first p95 of `blocks` was 391.9 ms against a limit of 400. Larger blocks need fewer scales and may run faster, with some loss of precision: in the [Linux parity study](../../benchmarks/results/adapter/parity/fourth/linux-parity-study.json) of another model the largest gap was 0.074 instead of 0.059. |
| `rows-dynamic` | one scale per token | dynamic int8 per channel with reduced range | `dynamic` was about twice as fast. On CPUs without VNNI its sums can saturate, and reduced range is the usual remedy: in the [Linux parity study](../../benchmarks/results/adapter/parity/fourth/linux-parity-study.json) of another model it cut the largest gap from 0.977 to 0.204. |

`ettin-68m` gets no further recipe. Its `blocks` build failed on time only, and the diagnosis does not cover it.

## Checks and pick

The checks are the ones in the code at `157267c`, unchanged:

- weights up to 200 MB, peak memory up to 700 MB, p95 up to 400 ms per 1,000 characters on a CI runner;
- the same spans as the 32-bit model in the five fixed sentences;
- the 32-bit export gives the same spans as the upstream model;
- validation precision of at least 0.80 on both halves.

Among the builds that pass all of them, the highest validation primary recall wins. Within 0.01, the smaller file wins.

## Measurement

- One CI run, validation documents only. The figures of the first run that finishes count, pass or fail.
- A run that stops before it gives figures, through a failed runner or a bug that prevents a build, may be repeated. A build that gave figures is not changed and measured again.
- Later runs of the same recipes are reported as run-to-run spread. They do not replace the first figures.
- If no build passes, there are no further recipes. Stage 3 then goes on with rules only, which the design allows, and the question of a tagger goes to the owner with the figures.
