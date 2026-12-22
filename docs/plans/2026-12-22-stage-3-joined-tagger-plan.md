# Stage 3: two taggers together on larger machines, plan

2026-12-22. Written before the two taggers were scored together. It covers quality on validation data only. No model runs, and nothing is timed. It changes neither [addendum 2](2026-12-22-stage-3-design-addendum-2.md) nor [addendum 3](2026-12-22-stage-3-design-addendum-3.md).

## Question

Tiers may use different taggers. `ettin-68m` finds more addresses, `openmed-small` more names and non-English values. Is the engine with both better than the engine with `ettin-68m` alone, without losing precision?

## What was known when this was written

The single result of each model, on the same documents that are used here:

| Validation, 1,654 documents | Primary | G (precision) | TAB direct (precision) | Names | Addresses | Non-English | Traps per 1,000 |
|---|---|---|---|---|---|---|---|
| `openmed-small`, 32-bit | 0.9814 | 0.9772 (0.9957) | 0.9856 (0.8991) | 0.965 | 0.934 | 0.893 | 0 |
| `ettin-68m`, `blocks`, int8 | 0.9785 | 0.9728 (0.9945) | 0.9842 (0.9181) | 0.838 | 0.973 | 0.675 | 0 |

The idea of joining them came from these figures. No figure of the two together was known.

## How the spans are joined

The engine runs once with each model's spans, exactly as it ran for the single results. The result is the union of the two outputs: a character is redacted when either run redacts it. The two models' spans are not mixed before the engine's own steps, because a merged span could then be dropped by the trap filter although one model alone would have kept it.

## What follows from this before any scoring

The scorer counts characters. A union never uncovers one, so names, addresses, non-English values, primary recall and every other recall are at least as high as the better of the two models. The conditions on recall below are therefore met by construction, and passing them is not evidence. **The score decides only precision, traps and the precision floors**, and it shows how large the gain is.

## Fixed

| Item | Value |
|---|---|
| `openmed-small` | 32-bit spans stored by run 50832227319, four files, SHA-256 in `python/lumen_lab/pii/tagger_joined.py` |
| `ettin-68m` | int8 `blocks` spans stored by run 50991026899, SHA-256 `07a4aeae16ae23df1d56a0c4d20dd136f468fad1a6ebec7952d310d7d02ef4c3` |
| Threshold | 0.80 for both, as it already is |
| Labels, rules, word lists | those of the design, unchanged |
| Engine | the prototype of design appendix A, pinned by hash, so the figures are estimates for the Rust engine |
| Documents and scoring | the 1,654 validation documents, `pii/score.py`, label set `all` |

Before it scores the union, the program must reproduce both single results exactly. Otherwise it stops.

## Rule

All conditions must hold, on unrounded figures. The comparison is `ettin-68m` alone, the only candidate for the laptop.

1. Precision at least 0.80 on G and on TAB.
2. No loss against `ettin-68m` in addresses, primary recall, and precision on G and on TAB.
3. Names and non-English values each at least 0.05 higher than with `ettin-68m`.
4. At most 10 trap false positives per 1,000, and every preregistered floor.

If one is missed, the two taggers together are not proposed for any tier.

## Is it worth the extra time and memory?

A pass here is not enough. The two files hold about 640 MB (566 and 74), against 74 MB for the laptop's model, and both models run on every text. A later rule, written before any timing, sets the limits for time and memory on the machine named for `standard`. The gain in condition 3 is what has to justify that cost.

If `ettin-68m` misses its time limit under addendum 3, any later use of it needs the owner's decision, and that includes this one.

## Once

The union is scored once. Nothing is changed after the result. A repeat is allowed only when the program stops before it gives figures. No test data is read or generated. Validation has been used many times, so the result can guide a choice but supports no public claim.

## Amendment of 2026-12-22, before scoring

The joined spans had not been scored when this was written. Where this section differs from the text above, this section holds.

**Precision.** The rule asked for at least 0.80 on both halves and no loss of precision against `ettin-68m`. It now asks for at least 0.85 on both halves, the limit in section 10 of the [Stage 3 design](2026-12-22-stage-3-design.md), and no longer for "no loss". The reason is the known single-model figures: TAB precision is 0.899 for `openmed-small` and 0.918 for `ettin-68m`, which made a miss nearly certain. For redaction, missing a real value is worse than hiding some harmless text. The other conditions stay, including no loss in addresses and primary recall.

**What a pass means.** Joining cannot lower recall, by construction. A pass shows only that the cost in precision stays within the limit. It is no proof of a better tagger.

**What the first table reports.** Beside the gains in names and non-English values, it gives the exact precision loss against `ettin-68m` and against the rules alone, for each half. Every difference has a 95% interval from a paired bootstrap over documents, with G and TAB resampled separately, 10,000 draws and seed 20261221. It also gives the harmless letters and digits hidden in addition, per 1,000 letters and digits of text, for each half. The program must compute these before the one scoring starts.

**The engine.** Its rule is unchanged. Any tagger still has to meet section 10 in the Rust engine before a scored run.

The models' thresholds stay as they are, and there is no second scoring with other settings.
