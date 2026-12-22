# Stage 3: a stronger tagger for larger machines, proposal

2026-12-22. A proposal, not a plan in force. Its figures come from results already in the repository, and nothing new was measured for it. It does not reopen the [closed list of recipes](2026-12-22-stage-3-tagger-recipes.md), and [addendum 2](2026-12-22-stage-3-design-addendum-2.md) stays as published.

## Recommendation

Different tiers may use different taggers. For `standard` and above, use `openmed-small` in 32-bit together with `ettin-68m`, if the pair passes a rule for time and memory that is written before any timing. The laptop (`lite`) keeps whatever [addendum 3](2026-12-22-stage-3-design-addendum-3.md) decides.

On larger machines, names and non-English values decide. Primary recall barely separates the candidates, so the new rule has to say this openly.

## Why these two

| Validation, 1,654 documents | Primary recall | Names | Addresses | Non-English | Precision, G / TAB |
|---|---|---|---|---|---|
| `ettin-68m`, `blocks`, int8 | 0.978 | 0.838 | 0.973 | 0.675 | 0.994 / 0.918 |
| `openmed-small`, 32-bit | 0.981 | 0.965 | 0.934 | 0.893 | 0.996 / 0.899 |
| Joined | 0.983 | 0.965 | 0.996 | 0.921 | 0.994 / 0.899 |

- `openmed-small` alone misses more addresses than `ettin-68m`: 0.934 against 0.973. A larger machine should not leak more addresses than a laptop, so it is not proposed alone where the laptop runs `ettin-68m`.
- The pair keeps the better figure of each model. That is so by construction. Its cost is in the [plan and result](2026-12-22-stage-3-joined-tagger-plan.md): lower precision on TAB, and about 26 harmless letters and digits hidden per 1,000 in non-English documents, against 14 with `ettin-68m` alone.

## Why 32-bit

All six int8 builds of `openmed-small` met the limits for size, memory and time on an AMD EPYC 7763. All six failed one check: int8 and 32-bit must give the same spans on five fixed sentences.

| Build | Run | Different spans (allowed: 0) |
|---|---|---|
| `cells-blocks` | 51005077481 | 1 |
| `rows-blocks` | 51005077481 | 1 |
| `rows-wide` | 51005077481 | 1 |
| `blocks` | 50991026899 | 2 |
| `rows-dynamic` | 51005077481 | 7 |
| `dynamic` | 50991026899 | 16 |

A 32-bit file has no int8 step, so this check does not apply, and a check that was failed does not have to be loosened. The price is memory and time.

## What is not known

`standard` starts at 11,264 MiB of memory and 4 physical cores (`Profile::select`).

| `openmed-small`, 32-bit | Known | Missing |
|---|---|---|
| Weights | 566 MB, about 640 MB with `ettin-68m` | size as ONNX |
| Peak memory | 1,248 MB in PyTorch | in ONNX Runtime, with both models |
| p95 per 1,000 characters | 637 ms in PyTorch on a CI runner | in ONNX Runtime, with both models, on a `standard` machine |

**Time is the open risk.** 637 ms is above the limit of 400 ms before the second model is added.

## Points for the rule on time and memory

These values are suggestions, made with the figures above in view. The rule itself must be committed before any timing.

1. **Candidate:** the pair only, and only if `ettin-68m` passes addendum 3. Otherwise any use of it needs the owner's decision. Same revisions, threshold of 0.80 and engine; nothing is fitted.
2. **Machine, an idea only:** the standard Linux runner hosted by GitHub, with one processor named beforehand. It is free. It has 4 logical CPUs, probably 2 physical cores, which is below the floor of 4. A pass there would be on a weaker machine than `standard` asks for; a miss would not show that a real `standard` machine misses.
3. **Limits:** 400 ms at p95, unchanged; peak memory 2,000 MB; weights 700 MB in total. Load, repeat and crash rules as in addendum 3.
4. **Same spans:** the ONNX file gives the same spans as the upstream model on the five fixed sentences.
5. **Quality:** settled by the one result of the pair. Section 10 of the [design](2026-12-22-stage-3-design.md) still has to be met in the Rust engine.
6. **If it fails:** larger machines use the laptop's setting. No other candidate follows, and the miss is published.

Validation has been used many times. It can guide a choice but supports no public claim. A claim for larger machines needs its own preregistration and fresh test data; the scored run already planned covers the laptop's setting only.

## What changes in the product

- The design promises the same model on every tier, so that a preview and a package agree across machines. With two settings, `redactor_version` differs between tiers, and it is part of the content hash. Moving a share between tiers then asks for a new preview. That is safe, but users will notice it.
- `lumen pull` needs a second model file. The owner's approval of a public repository covers one converted tagger, so a second file needs a new approval.
- Licence of `openmed-small`: Apache-2.0, trained on `nvidia/Nemotron-PII` (CC BY 4.0), as checked in the design.

## Decisions for the owner

1. Is a new preview acceptable when a share moves between tiers?
2. Which free machine stands for `standard`, given that the hosted runner is probably below its floor?
3. Is the cost in non-English text acceptable for the gain in names and non-English values?
4. May a second converted tagger be published?

## Order

The timing of `ettin-68m` comes first, because it decides whether the pair is a candidate at all. Then the decisions, the committed rule, the export, and the timing.
