# C2 miss audit: result

**The second data round is not allowed.** The largest family, `paraphrase`, holds 19 of the 100 sampled errors; the preregistered rule needs 40. The track stops and goes to the owner.

Protocol: [btm-c2-audit-protocol.md](btm-c2-audit-protocol.md), pushed before any erroneous claim was opened. Ids and labels: `btm-c2-audit-sample.json` and `btm-c2-audit-labels.jsonl`. Counts: `btm-c2-audit.json`, from `benchmarks/train/btm/audit_c2.py tally`.

## Sample

`btm-b4-teacher-s0` makes 899 errors on the 3,835 dev-B claims at cut 0.633825: 601 false rejections and 298 false acceptances. 100 were drawn with seed 0: 61 false rejections and 39 false acceptances.

## Families

| family | of 100 | false rejections | false acceptances |
| --- | ---: | ---: | ---: |
| `paraphrase` | 19 | 16 | 3 |
| `extrinsic` | 18 | 8 | 10 |
| `opinion` | 10 | 9 | 1 |
| `swap_negation` | 9 | 0 | 9 |
| `partial` | 7 | 2 | 5 |
| `joint_support` | 7 | 6 | 1 |
| `temporal_unit` | 5 | 2 | 3 |
| `multi_sentence` | 2 | 2 | 0 |
| `long_context` | 1 | 1 | 0 |
| `world_knowledge` | 0 | 0 | 0 |
| `other` | 0 | 0 | 0 |
| no family (`label_wrong`) | 22 | 15 | 7 |

The verdict does not hang on the `label_wrong` rule: putting those 22 back into the families their claims turn on leaves every family below 40, the largest being `extrinsic` at 30.

## Gold labels

| | of 100 | false rejections (61) | false acceptances (39) |
| --- | ---: | ---: | ---: |
| `fine` | 47 | 30 | 17 |
| `ambiguous` | 31 | 16 | 15 |
| `label_wrong` | 22 | 15 | 7 |

In this pass fewer than half of the sampled errors are clear teacher mistakes. This is one non-blind model labeller looking only at items the teacher got "wrong", which is where bad labels collect. It says nothing about the label error rate of dev as a whole, no gold label is changed, and no score or bar moves.

## By subset

ExpertQA 23, RAGTruth 15, AggreFact-XSum 11, Lfqa 10, TofuEval-MeetB 10, ClaimVerify 9, TofuEval-MediaS 9, FactCheck-GPT 6, AggreFact-CNN 3, Wice 3, Reveal 1. Two sampled errors have a score of exactly 0.0.

## Limits

- One language-model labeller, no second pass and no owner check. The families overlap and the priority order settles ties between them, so single items could move. No family is near 40.
- The whole pass was quick: the protocol was pushed at 09:40:39 UTC and the labels at 09:44:25 UTC, under four minutes for 100 items. That is a further reason to read single labels as rough.
- Documents over 3,200 characters were read as an excerpt of the sentences closest to the claim; keyword searches of the full text were run where the excerpt did not settle the item.
- The counts do not explain the 3.7-point gap by themselves: the audit samples errors, not the claims the teacher got right.
