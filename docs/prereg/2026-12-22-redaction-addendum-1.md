# Addendum 1 to the redaction preregistration

Written on 2026-12-22, before any G test document was generated and before any test split of TAB or N was read for it. It belongs to [`2026-12-20-redaction.md`](2026-12-20-redaction.md), which stays byte for byte as it was: SHA-256 `e3acaa285d326ed8da253594feffcd6d036ed80e82fb122f5bc13aa2234d56f1`. That value is the test seed.

## The power requirement is not met, and the run goes ahead

The preregistration asks for at least 80% power for a true difference of 0.03 before the run. That is not reached. The owner decided on 2026-12-22 to do the one scored run anyway.

Power is the chance that the lower bound is above 0. The value in brackets is the chance that the point difference is also at least 0.03. All rows use 1,260 English G documents and 127 TAB documents.

| Pair on validation | Standard error | 0.03 | 0.04 | 0.05 | Basis |
| --- | --- | --- | --- | --- | --- |
| `gliner2-fastino` and `nvidia-gliner-pii`, the preregistered pair | 0.0205 | 33% (33%) | 52% (52%) | 70% (70%) | measured, [`power-sensitivity.json`](../../benchmarks/results/pii/validation/power-sensitivity.json), run 50832227319 at commit ff80d68 |
| Prototype engine and `gliner2-fastino` | 0.0133 | 60% (49%) | 86% (77%) | 97% (94%) | estimate, [design](../plans/2026-12-22-stage-3-design.md) section 2 |

The second row is an estimate because it comes from a Python prototype with a 32-bit tagger, not from the engine that will be scored, and its predictions are not committed. The first row is the measured one. The requirement is missed on both rows, and nothing in this addendum relies on the second.

A larger G does not help, because TAB sets the limit. For the preregistered pair the standard error is 0.0045 on the G half alone and 0.0407 on the TAB half alone, and power at 0.03 stays at 33% with 1,260, 5,040 or 20,000 G documents (same file). TAB test has 127 documents and cannot be enlarged. G stays at 1,400 documents.

So a true gain near 0.03 is more likely than not to be reported as a miss on the measured pair. A miss does not show that the engine is no better than the best rival, and the report will say so next to the interval.

## The fixed threshold

The preregistration lets Stage 3 fit its engine with "the same three freedoms or fewer". The engine keeps tagger spans with a score of at least 0.80, for every label, and its own output has one setting: label set `all`, threshold 0. The operating rule is not run on it, so it fits none of the three. The owner decided on 2026-12-22 that this counts as "or fewer".

The value was chosen after seeing prototype results on validation at 0.30, 0.50, 0.80 and 0.90 (design, section 5.4). It gave up a little recall for fewer trap false positives. It does not change after this addendum.

## What does not change

The primary metric, the superiority rule, every floor, the rivals and their stored settings, the test sets, the seed and the number of runs stay as preregistered. There is one scored run. A miss is published as a miss, and a second attempt needs a new test seed, a new preregistration and the first result beside it.

No test data is generated before this file is reviewed and merged.
