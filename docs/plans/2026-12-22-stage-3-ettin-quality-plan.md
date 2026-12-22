# Stage 3: quality of `ettin-68m` with `blocks`, plan

2026-12-22. Written before this build was scored. The owner approved a new test of this one build on 2026-12-22. This plan covers its first step, quality on validation data. A speed rule follows in a separate addendum, and only if this step passes.

## What is known before the measurement

- [Addendum 2](2026-12-22-stage-3-design-addendum-2.md) selects no tagger. This build failed on time only: 490.6 ms per 1,000 characters on an AMD EPYC 7763, limit 400. That result stays published.
- The repository holds no figure for how much personal data the engine finds with this build.
- Rules only reach a primary recall of 0.924 in the prototype and 0.926 in the Rust engine.

## What is measured

The prototype of [design](2026-12-22-stage-3-design.md) appendix A, with this build's int8 spans added to the rules. The figure is an estimate for the Rust engine, like every prototype figure in the design.

| Item | Fixed value |
|---|---|
| Model | `kalyan-ks/ettin-68m-nemotron-pii` at `7d166a6dcb6c2966d45dde4b9ae851f7dc37ecb0`, recipe `blocks` |
| `model.onnx` SHA-256 | `4d37d061c91fd7584187dea30a023dbeb1f28d00d9460a7a10dfe16a38be629e` |
| Spans | `spans-ettin-68m-blocks.json`, artifact `tagger-measurements` of run 50991026899, the run that counts |
| Spans SHA-256 | `07a4aeae16ae23df1d56a0c4d20dd136f468fad1a6ebec7952d310d7d02ef4c3` |
| Data | the 1,654 validation documents: 1,400 of G, 254 of TAB dev and train |
| Threshold | 0.80 for every label |
| Labels used | those of design section 4.4 |
| Scoring | `pii/score.py`, unchanged; label set `all`, threshold 0 on the engine's output |
| Code | `python/lumen_lab/pii/tagger_quality.py`, which reads the prototype from appendix A and checks its SHA-256 |

No model runs in this step. The spans come from the run whose size, memory and time were counted.

## Controls, first

The harness must give these known figures to three decimals before it scores the build:

| Input | Expected |
|---|---|
| Rules only | primary 0.924, G 0.947 (precision 0.996), TAB direct 0.900 (0.955), no trap |
| `openmed-small`, 32-bit, spans of run 50832227319 | primary 0.981, G 0.977 (0.996), TAB direct 0.986 (0.899), no trap, names 0.965, addresses 0.934, non-English 0.893 |
| `openmed-small` with `cells-blocks`, `rows-blocks` and `rows-wide`, run 51005077481 | primary 0.981 each |

If a control differs, the harness is corrected and the controls run again. The build is not scored until all of them match. The program enforces this.

## Rule

The step passes when all three hold, on unrounded figures:

- primary recall at least 0.96;
- character precision at least 0.80 on G;
- character precision at least 0.80 on TAB.

If one is missed, the test of this model ends. No speed rule is written and nothing is timed.

Also reported, without a part in the rule above: names, addresses, non-English documents, TAB direct recall, trap false positives, every type, and the stricter conditions of design section 10 (precision 0.85 on both halves, at most 10 trap false positives per 1,000, every preregistered floor). Those conditions stay in force for the scored run. If the step passes but one of them is missed, the work stops before a speed rule and the question goes to the orchestrator.

## Once

The build is scored once. The threshold, labels, word lists and patterns do not change after the result. A repeat is allowed only when the program stops before it gives figures. No test data is read or generated.
