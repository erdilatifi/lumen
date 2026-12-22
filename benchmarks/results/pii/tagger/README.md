# Stage 3 tagger builds

Size, memory, time and int8 agreement of the tagger builds, on a CI runner. Validation documents only (1,654). No build is eligible, so no tagger is selected. The decision is in [design addendum 2](../../../../docs/plans/2026-12-22-stage-3-design-addendum-2.md).

| Folder | Run and commit | Holds |
| --- | --- | --- |
| `50991026899` | run 50991026899 at `9adc93e` | first four builds; these figures count |
| `50998713395` | run 50998713395 at `157267c` | the same four files again, as run-to-run spread; `loss-openmed-small.*` is the diagnosis |
| `51005077481` | run 51005077481 at `3895a6a` | the four recipes of the [closed list](../../../../docs/plans/2026-12-22-stage-3-tagger-recipes.md); these figures count |

The files are from the artifacts `tagger-measurements` and `tagger-loss`, unchanged. The predicted spans are not committed. In `differences`, each entry is the sentence number, start, end and label of a span that only one of the two models gives at threshold 0.80.
