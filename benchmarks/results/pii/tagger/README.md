# Stage 3 tagger builds

Size, memory, time and int8 agreement of the tagger builds, on a CI runner. Validation documents only (1,654). No build is eligible, so no tagger is selected. The decision is in [design addendum 2](../../../../docs/plans/2026-12-22-stage-3-design-addendum-2.md).

| Folder | Run and commit | Holds |
| --- | --- | --- |
| `50991026899` | run 50991026899 at `9adc93e` | first four builds; these figures count |
| `50998713395` | run 50998713395 at `157267c` | the same four files again, as run-to-run spread; `loss-openmed-small.*` is the diagnosis |
| `51005077481` | run 51005077481 at `3895a6a` | the four recipes of the [closed list](../../../../docs/plans/2026-12-22-stage-3-tagger-recipes.md); these figures count |

The files are from the artifacts `tagger-measurements` and `tagger-loss`, unchanged. The predicted spans are not committed. In `differences`, each entry is the sentence number, start, end and label of a span that only one of the two models gives at threshold 0.80.

## Quality of `ettin-68m` with `blocks`

`ettin-quality` holds the validation result of the prototype engine with this build, under the [plan](../../../../docs/plans/2026-12-22-stage-3-ettin-quality-plan.md) committed at `283a7c2` before the build was scored. `controls.json` reproduces the known figures of the harness and `quality.json` is the one result. The figures are estimates for the Rust engine.

| Validation, 1,654 documents | Primary recall | G (precision) | TAB direct (precision) | Names | Addresses | Non-English | Trap per 1,000 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Rules only | 0.924 | 0.947 (0.996) | 0.900 (0.955) | 0.525 | 0.779 | 0.336 | 0 |
| `openmed-small`, 32-bit, for comparison | 0.981 | 0.977 (0.996) | 0.986 (0.899) | 0.965 | 0.934 | 0.893 | 0 |
| `ettin-68m`, `blocks`, int8 | 0.978 | 0.973 (0.994) | 0.984 (0.918) | 0.838 | 0.973 | 0.675 | 0 |

The build passes the rule of the plan: primary recall at least 0.96 and precision at least 0.80 on both halves. It also meets the validation conditions of design section 10 that this step can check. It finds fewer names and fewer non-English values than `openmed-small`.

This result does not select the build. Its time is still to be measured under [design addendum 3](../../../../docs/plans/2026-12-22-stage-3-design-addendum-3.md).

## Quality of both taggers together

`joined/quality.json` is the one result of `openmed-small` (32-bit) and `ettin-68m` (`blocks`, int8) together, under the [plan](../../../../docs/plans/2026-12-22-stage-3-joined-tagger-plan.md). A character is hidden when the engine hides it with either model. The program was committed at `765c09e` before the pair was scored. The figures are estimates for the Rust engine.

| Validation, 1,654 documents | Primary recall | G (precision) | TAB direct (precision) | Names | Addresses | Non-English | Trap per 1,000 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Rules only | 0.924 | 0.947 (0.996) | 0.900 (0.955) | 0.525 | 0.779 | 0.336 | 0 |
| `ettin-68m`, `blocks`, int8 | 0.978 | 0.973 (0.994) | 0.984 (0.918) | 0.838 | 0.973 | 0.675 | 0 |
| `openmed-small`, 32-bit | 0.981 | 0.977 (0.996) | 0.986 (0.899) | 0.965 | 0.934 | 0.893 | 0 |
| Joined | 0.983 | 0.980 (0.994) | 0.986 (0.899) | 0.965 | 0.996 | 0.921 | 0 |

The pair passes the rule of the plan as amended before the scoring. The first version allowed no loss of precision and would have been missed. Recall could not fall, by construction, so this is no proof of a better tagger: it shows that the cost in precision stays within the limit of 0.85. Precision on G covers its English documents only. In the non-English documents the pair hides 25.6 harmless letters and digits per 1,000, against 13.9 for `ettin-68m` alone. The plan lists all differences with their intervals.

This result does not select the pair for any tier. Its time and memory are not measured.
