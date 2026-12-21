# C2 miss audit: protocol

Written on 2026-12-21, after the C2 read and before any erroneous claim or its document was opened. It fixes what the preregistration leaves open and changes no rule.

## Rules that bind

From `docs/prereg/2026-12-13-beat-the-market.md`:

- P-B4: "**Second data round:** allowed once, only if the error audit attributes at least 40% of the 100 sampled errors to one family. After it, each model is judged again by the same rule."
- Addendum of 2026-12-14, step 4 and 5: the round is followed by one retrain of the teacher. A second miss stops the track and goes to the owner.

From `docs/plans/2026-12-beat-the-market.md`, B4: "Dev error audit: kept and caught per subset, plus 100 sampled errors sorted by family. If one family dominates, one second data round targets it."

Neither document defines the families of an error. They are defined below.

## Error and sampling frame

- **Model:** `btm-b4-teacher-s0`, scores in `btm-c2-teacher-items.jsonl`.
- **Cut:** 0.633825, the supported cut fitted on dev-A in the C2 read.
- **Error:** a dev-B claim where `score >= 0.633825` differs from `label == 1`. A false rejection is a supported claim below the cut; a false acceptance is an unsupported claim at or above it.
- **Frame:** all errors on dev-B, the half P-B4 scores on. dev-A errors are excluded, because the cut was fitted there.
- **Draw:** 100 errors, simple random sample without replacement, `random.Random(0).sample` over the frame sorted by (subset, `i`). No stratification. The ids are in `btm-c2-audit-sample.json`, committed with this protocol.

## Families

The ten categories are those of the M57 autopsy (`benchmarks/aggrefact/autopsy.py`), fixed in the repo before this audit, plus `other`. A family is what the claim turns on against its document: the property a data round would have to teach. It is the same whichever way the teacher erred.

Each error gets exactly one family. When more than one fits, the first in this order wins:

| order | family | test |
| ---: | --- | --- |
| 1 | `swap_negation` | the claim changes or preserves, against the document, a named entity, number, role, direction, quantifier or polarity, and the decision turns on that value or negation |
| 2 | `temporal_unit` | the decision turns on a date, time order, duration, tense, unit, currency or version |
| 3 | `extrinsic` | the claim states a detail (entity, number, date, cause, attribute or event) that the document neither states nor implies |
| 4 | `partial` | the document supports part of a single statement, or a weaker form of it (hedged, narrower, attributed), and the rest is overstated |
| 5 | `opinion` | the claim is an opinion, advice, a meta statement about the text or otherwise not checkable against it |
| 6 | `world_knowledge` | deciding needs a fact from outside the document |
| 7 | `long_context` | the document is over 6,000 characters and the deciding evidence starts after character 6,000 |
| 8 | `joint_support` | deciding needs two or more separate places in the document combined, including fusion in a summary |
| 9 | `multi_sentence` | the claim has two or more sentences, all supported, and one of them alone would explain the rejection |
| 10 | `paraphrase` | the evidence is in one place and the claim rewords, abstracts or summarises it |
| 11 | `other` | none of the above, including a claim too broken to assess |

Order 1 and 2 overlap on numbers: a changed quantity is `swap_negation`; a changed date or unit is `temporal_unit`.

Direction (false rejection or false acceptance), subset, document length outside test 7 and a score of 0.0 are reported but are not families.

## Gold labels

Each item also gets `fine`, `ambiguous` or `label_wrong`.

- `label_wrong`: the document clearly shows the gold label is wrong, so the teacher did not err in substance. The item stays among the 100 and counts towards **no** family. This can only make 40% harder to reach.
- `ambiguous`: a careful reader could defend either label. The item keeps its family and counts.

Label errors and ambiguous items are reported per direction. No gold label is changed and no score is recomputed.

## The 40% rule

- The denominator is 100, the number sampled.
- The round is allowed if and only if the largest family holds **at least 40** of the 100. `other` cannot meet the rule.
- Families are not merged, split or redefined after an error has been opened. Directions are not added up into a family.
- **Ties:** a tie below 40 changes nothing. If two families both reach 40, the one earlier in the order is targeted.
- The verdict rests on this one pass. No second sample is drawn and no item is replaced.

## Who labels

One model session (Claude Sonnet 5.5), not blind: it sees the claim, the gold label, the teacher's score and the document. For long documents it reads an excerpt and searches the whole text. There is no second labeller and no owner check, so the counts carry labeller error that the sampling interval does not cover.

## What is committed

Item ids (subset and `i`), family, label doubt, direction, score and counts. No claim, document or quotation from the dataset. The dataset is `lytang/LLM-AggreFact` at the revision pinned in `benchmarks/aggrefact/run.py`, dev split only; the test and lock splits are not opened.
