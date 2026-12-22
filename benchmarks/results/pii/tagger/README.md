# Stage 3 tagger builds

Size, memory, time and int8 agreement of the tagger builds, on a CI runner. Validation documents only (1,654). No build is eligible, so no tagger is selected. The decision is in [design addendum 2](../../../../docs/plans/2026-12-22-stage-3-design-addendum-2.md).

| Folder | Run and commit | Holds |
| --- | --- | --- |
| `50991026899` | run 50991026899 at `9adc93e` | first four builds; these figures count |
| `50998713395` | run 50998713395 at `157267c` | the same four files again, as run-to-run spread; `loss-openmed-small.*` is the diagnosis |
| `51005077481` | run 51005077481 at `3895a6a` | the four recipes of the [closed list](../../../../docs/plans/2026-12-22-stage-3-tagger-recipes.md); these figures count |

The files are from the artifacts `tagger-measurements` and `tagger-loss`, unchanged. The predicted spans are not committed. In `differences`, each entry is the sentence number, start, end and label of a span that only one of the two models gives at threshold 0.80.

## Quality of `ettin-68m` with `blocks`

`ettin-quality` holds the validation result of the prototype engine with this build. The rule and the program were committed before the build was scored, at `283a7c2` in the history of pull request #132. The build was scored once. `controls.json` reproduces the known figures of the harness and `quality.json` is the one result. The figures are estimates for the Rust engine.

| Validation, 1,654 documents | Primary recall | G (precision) | TAB direct (precision) | Names | Addresses | Non-English | Trap per 1,000 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Rules only | 0.924 | 0.947 (0.996) | 0.900 (0.955) | 0.525 | 0.779 | 0.336 | 0 |
| `openmed-small`, 32-bit, for comparison | 0.981 | 0.977 (0.996) | 0.986 (0.899) | 0.965 | 0.934 | 0.893 | 0 |
| `ettin-68m`, `blocks`, int8 | 0.978 | 0.973 (0.994) | 0.984 (0.918) | 0.838 | 0.973 | 0.675 | 0 |

The build passes the rule: primary recall at least 0.96 and precision at least 0.80 on both halves. It also meets the stricter conditions for a scored run that this step can check: precision at least 0.85 on both halves, at most 10 trap false positives per 1,000 and every preregistered floor. It finds fewer names and fewer non-English values than `openmed-small`.

This result does not select the build. Its time is not measured yet. The first two timings used the same file and a limit of 400 ms per 1,000 characters at p95 that named no processor: 490.6 ms on an AMD EPYC 7763 (run 50991026899, the run that counts, missed) and 206.7 ms on an Intel Xeon 6975P-C (run 50998713395, met). The next timing keeps the limit and names the machine beforehand, a laptop with an AMD Ryzen 7 5700U. Its rule is [preregistered](../../../../docs/prereg/2026-12-22-ettin-68m-timing.md), and `python/lumen_lab/pii/tagger_timing.py` applies it: the median p95 of three valid passes at 2 threads, in at most six started passes. A miss ends the test, and the result is published either way.
