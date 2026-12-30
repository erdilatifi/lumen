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
