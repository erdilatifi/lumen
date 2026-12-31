# Document-level training items (G1)

Written on 2026-12-30, before any item is generated. The input change alone did not pass its rule ([whole-chunk evidence](2026-12-30-whole-chunk-evidence.md)): our own checker gained 0.0087 macro AUROC on dev-B against the 0.02 it needed. The next step is training data that looks like the task: whole passages, claims that join sentences, and errors that small models make by themselves.

## Data

- **Documents:** 9,400 passages of 160 to 1,000 words from Wikipedia, Wikinews, Project Gutenberg and the 2024 Federal Register (`long_documents.py`, seed 1). A document that shares any 8 words in a row with a benchmark document or claim is dropped, as are the pages WiCE uses. Benchmark labels are not on the machine.
- **Writers:** Qwen3-8B for joined claims and edits, Qwen3-1.7B for free summaries. Both Apache-2.0.
- **Judges:** Qwen3-8B and Gemma-4-12B, as in B3. A supported item needs both at 0.70 or more, an unsupported item both under 0.05. Everything between is dropped.

| Family | Label | How |
| --- | --- | --- |
| chain | supported | one sentence from 2 to 4 neighbouring sentences, at most 5 copied words in a row |
| deletion | unsupported | the same claim after its key sentence and near repeats are removed |
| swap, negation, addition | unsupported | one small edit of the chain claim |
| natural | as judged | sentences of a free four-sentence summary at temperature 0.9 |

The scope family stays out: it failed the first B3 label check. Meetings and dialogues are not covered, because no cleared source is ready. Two of the eleven benchmark subsets are of that kind.

## Pilot

One run of at most 1.5 GPU hours. It may change only the number of workers, slots, documents and hours. It may change a prompt or filter once, and only if a family keeps under 10% of its tries. Pilot items are not used for training if a prompt or filter changes afterwards.

## Pass rule

1. **Size:** at least 25,000 items after the overlap checks, with at least 30% of each label.
2. **Overlap:** no item whose claim, normalised, equals a benchmark claim or a safety-floor claim, and none that shares 13 words in a row with a benchmark document. Such items are dropped before counting.
3. **Labels:** a person labels 200 items blind, 80 supported and 120 unsupported, spread over the families. The one-sided 95% upper bound of the error rate is at most 6%, and no family has more than 2 wrong. This is the B3 rule.

If the label check fails, the worst family is removed or tightened once and 200 new items are labelled. A second failure stops this data.

No model that uses these items is released before rule 3 passes. Training for research may start after rules 1 and 2, and its result counts only if rule 3 passes.

## Revision after the pilot, 2026-12-31

The pilot finished 137 of 150 passages in 50 minutes and kept 501 items: 404 supported and 97 unsupported (19%). At that mix the full run would fail pass rule 1. Reading the items showed why, and showed two faults:

- Passages from Wikipedia and Wikinews can have holes where a template was removed ("altitudes ranging from . But").
- Summary sentences were cut at abbreviations ("was born in St."). With the holes, about a third of the 24 natural unsupported items were broken text and not a wrong claim.
- The writer often returned the claim unchanged when asked for a swap: 19 changed claims from 64 requests.

One revision is made, before the full run:

1. A passage with a hole is skipped. 8,565 of the 9,400 passages stay.
2. Sentences are not cut at common abbreviations, and a claim that ends in one or has a hole is dropped.
3. An unchanged edit is asked for once more, and counted.
4. A supported natural claim whose evidence is located also gets a deletion item, and one such claim per passage gets a swap. Before, only chain claims did.

**This departs from the pilot rule above.** That rule allowed a prompt or filter change only when a family keeps under 10% of its tries, and no family did. The faults were not foreseen when it was written. The pass rule, the judges and their thresholds are unchanged, no model has been trained or scored on any item, and the pilot items are not used. No further revision is made before the label check.

## Interrupted run, 2026-12-31

Both runs stopped when the second judge's server died: part 0 after 1,172 passages (7,130 items), part 1 after 1,902 (11,533 items). Those items are kept. A further run continues with the passages not yet done. Only the running of the servers changed: a dead server restarts, the prompt cache in main memory is off, and a failed run stops at once. Prompts, models, label rule and pass rule are the same.

## Rules 1 and 2, 2026-12-31

Passed. 25,547 items were made and 25,446 remain after the overlap checks, 55.1% of them supported. Rule 3, the blind label check, is open.
