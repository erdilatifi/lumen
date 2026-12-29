# Pre-registration: which sentences stop holding after a document changes

- Date: 2026-12-28
- Status: registered before any answer is written for it and before any method is run on it.
- Code: `lumen-lab change-proof-sheet` (collect, draw, blind sheet) and `lumen-lab change-proof` (gate). Tested on built inputs only.
- Deviations: logged at the end of this file, dated, with the reason.

## Question

A stored answer sentence cites a passage. The document gets a new version. Does Lumen say correctly, sentence by sentence, which sentences the new version still supports, and does it do so better than marking the whole page?

## Corpus and answers

- Documents, not used by Lumen for any earlier test, tuning or run, with their exact commits:

| Source | Files | Licence | N | N+1 |
| --- | --- | --- | --- | --- |
| `nodejs/node` | `doc/api/*.md` | MIT | `c5349f43cd66d2aa02d86414c9ed426f71d3ae48` (v24.0.0, 2025-05-05) | `1eaf8a9bd9b665c104bc49f1890e962dddc87d8c` (v26.0.0, 2026-05-04) |
| `vitejs/vite` | `docs/**/*.md` | MIT | `0c3125833033fec4356ab4e90e806e02e8644c40` (v5.0.0, 2023-11-16) | `b85f32275b443bf6b647572a9209f1e078b5b4dd` (v7.0.0, 2025-06-24) |

- Questions: for each file that differs between the two snapshots, in path order, one question per second-level heading of version N: "What does the documentation say about <heading>?". Stop at 1,000 questions.
- Answers: written by Lumen over version N. The answer model, checker, pipeline configuration and commit are recorded with the run before version N+1 is indexed. Version N+1 is then synced into the same collection, so that a file that is no longer at its path is marked removed and its old text stays readable, and the run waits until no sentence is being checked again.

## Items

The sources of a sentence are all documents that hold a supporting place of it. A document differs when its words differ between N and N+1; white space alone is no difference. One item is one answer sentence with at least one source that differs, and it is judged with all its sources, the unchanged ones too. Sentences whose sources are all unchanged are left out: no method is tested by them.

A source that is deleted or moved has no new version at its path. It differs, its new version is empty for every method, the sheet says that it is gone, and the number of such items is reported.

From all items, 160 that Lumen still shows as supported ("shown") and 140 that it does not ("flagged") are drawn at random, seed 20261228, fewer when a stratum has fewer. Rates over all items weigh each stratum by its share.

## Truth

The owner labels each item blind: `yes` when the new versions of its sources, read as a whole and taken together, still support every part of the sentence, else `no`. The sheet shows the sentence and, for each source, the old passages and the whole new version, in shuffled order, with no method's answer.

## Methods

| Method | A sentence is flagged when |
| --- | --- |
| `lumen` | its state after the sync and the new check is not `live` |
| `page` | at least one source differs |
| `words` | the largest share of the sentence's distinct words found in one stretch of any source, as long as the longest of the sentence and its old passages, is lower over the N+1 versions than over the N versions |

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
- One labeller, the owner. English technical prose only. Versions one year or more apart.
- A moved file counts as gone although its text may still exist at another path. This raises the true flags of all three methods alike.

## Blocked

- A hosted model to write the answers.
- The owner's labels.

## Deviations
