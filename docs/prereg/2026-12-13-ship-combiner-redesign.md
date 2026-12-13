# Ship the combiner: the one redesign

Fixed on 2026-12-13, after the first result of `2026-12-09-ship-combiner.md` was known and before this variant was run. It is chosen on the same dev claims and is reported as such.

## First result

Leave one subset out: AUROC +0.041, balanced accuracy +1.93 points, worst subset ClaimVerify -2.71 (allowed -2). Line 3 of the keep rule failed, so no weights were written. The full-dev fit chose `t_low` 0: the cuts only raise verdicts, and the held-out loss comes from raised false acceptances.

## The one change

The cuts are chosen so that no training subset loses any balanced accuracy against the product verdict (was: at most 1 point). The margin of 1 point did not carry over to a held-out subset. Inputs, gate, fit, folds and application are unchanged.

## Keep rule

Unchanged: lines 1 to 6 of `2026-12-09-ship-combiner.md`. No further variant. A miss on lines 1 to 3 means no weights file and the module ships inert.
