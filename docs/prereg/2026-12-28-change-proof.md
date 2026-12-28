# Pre-registration: which sentences stop holding after a document changes

- Date: 2026-12-28
- Status: registered before any answer is written for it and before any method is run on it.
- Code: `lumen-lab change-proof-sheet` (collect, draw, blind sheet) and `lumen-lab change-proof` (gate). Tested on built inputs only.
- Deviations: logged at the end of this file, dated, with the reason.

## Question

A stored answer sentence cites a passage. The document gets a new version. Does Lumen say correctly, sentence by sentence, which sentences the new version still supports, and does it do so better than marking the whole page?

## Corpus and answers

- Documents: rust-lang/book and rust-lang/reference (MIT or Apache-2.0), version N at the 2025 snapshot and version N+1 at the 2026 snapshot of `2026-11-20-real-edit-reanchoring.md`.
- Questions: for each file that differs between the two snapshots, in path order, one question per second-level heading of version N: "What does the documentation say about <heading>?". Stop at 1,000 questions.
- Answers: written by Lumen over version N. The answer model, checker, pipeline configuration and commit are recorded with the run before version N+1 is indexed. Version N+1 is then synced and the run waits until no sentence is being checked again.

## Items

One item is one answer sentence that has a supporting place in a document whose text differs between N and N+1. Sentences of unchanged documents are left out: no method is tested by them.

From all items, 160 that Lumen still shows as supported ("shown") and 140 that it does not ("flagged") are drawn at random, seed 20261228, fewer when a stratum has fewer. Rates over all items weigh each stratum by its share.

## Truth

The owner labels each item blind: `yes` when the new version, read as a whole, still supports every part of the sentence, else `no`. The sheet shows the sentence, the old passage and the whole new version, in shuffled order, with no method's answer.

## Methods

| Method | A sentence is flagged when |
| --- | --- |
| `lumen` | its state after the sync and the new check is not `live` |
| `page` | the words of the document differ between N and N+1 |
| `words` | the largest share of the sentence's distinct words found in one stretch of the document, as long as the longer of sentence and old passage, is lower in N+1 than in N |

Words are runs of letters and digits, case folded. No method is changed after the run.

## Gate

All three must hold:

1. The one-sided 95% Clopper-Pearson upper bound of sentences wrongly shown as supported by `lumen` is at most 3%.
2. The precision of `lumen`'s flags is higher than `page`'s.
3. `lumen` raises fewer false alarms than `page`: a smaller share of the still supported sentences is flagged.

The bound needs 0 wrong in 99 shown sentences, 1 in 157, 2 in 208 or 3 in 257. With 160 shown items the run passes with at most 1 wrong. With fewer than 99 it cannot pass.

On changed documents `page` flags every item, so points 2 and 3 are weak on their own. `words` is reported beside them, and no public text says Lumen is better than a word comparison unless it is better on both.

If the gate fails, the product says that a source changed and shows both texts, without saying a sentence is no longer true, and no comparison is published. The gate is not changed.

## Limits

- Sentences of one answer are not independent, so the bound is narrower than it should be.
- One labeller, the owner. English technical prose only. Snapshots a year apart.

## Blocked

- A hosted model to write the answers.
- The owner's labels.

## Deviations
