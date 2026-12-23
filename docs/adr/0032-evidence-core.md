# 0032. A checked sentence is linked to places in the documents, and a changed place makes it unchecked

Status: accepted (store part built 2026-12-23; no answer writes these rows yet)

## Context

A sentence of an answer is checked once, against the text of that moment. When the document changes later, the old verdict stays as it was and still reads as supported. Lumen needs to know which sentences rest on which places, and to stop trusting a sentence as soon as its place is different.

## Decision

1. **Four tables** (migration `0027_evidence_core.sql`). `spans` is a place in one revision of a document, `claim_evidence` links a sentence to places, `verdict_state` is what holds now, and `verdict_events` is how it got there. Offsets are code points (ADR 0003). Database triggers refuse a change to a span or an event.
2. **Three states.** `live` means the sentence is supported by its places. `dirty` means a place has changed and nobody has looked yet. `withdrawn` means a new check did not support it.
3. **The mark is part of the change.** A new revision or a removal and the marks that follow from it are one transaction. A database trigger marks a removal, so every piece of code that removes a document does it. There is no moment in which the new text is stored and the old verdict still holds.
4. **A place that only moved is linked again.** The new place must hold the same text. When the diff cannot follow a place and it is found by its text alone, the text directly before or after it must be the same too. Two places that end up as one count as one kept and one gone. In doubt the sentence becomes `dirty`.
5. **Only a new check ends `dirty`.** A result names the last event the check has seen. If a linked document changed again in the meantime there is a newer event, and the result is refused. A place in an older revision or in a removed document is refused as well.
6. **No rows means unknown.** Answers from before this migration have no rows and read as `unknown`, never as supported.
7. **Reading checks again.** A sentence is returned as supported only when it is `live`, a supporting place is linked, and every linked place is in the current revision of a document that is not removed.
8. **Workspace.** `spans` has a workspace. The other three tables take it from the sentence, and a sentence has the workspace of its collection, or `local` when it has none. None of the four has `created_by`, because no person makes these rows.

## Alternatives

- **Compare hashes when an answer is opened.** Nothing would have to be marked, but nobody could list what needs a new check, and every reader would have to remember to compare.
- **Mark in the background after an import.** Until that runs, or if it never does, a changed document would still support old sentences.

## Consequences

- Deleting an answer removes its links, state and events, and the spans that nothing uses any more. Spans of older revisions are removed at the same time.
- A `dirty` sentence keeps the places it had when it was last supported, so a check can compare the old text with the new.
- Every link of a sentence counts, also `context` and `contradict`. A change there makes the sentence `dirty`.
- Only the place itself is compared. Text added around it, such as "this no longer applies:", does not mark the sentence. The caller decides how large a place is.
- Going back to the old text does not bring `live` back. A check has to do that.
- Nothing deletes a document row today. Code that does must mark its sentences as removed first.

## Measured

One document with 1,000 linked sentences and about 94,000 characters is written again, 40 times per case, each time on a fresh copy of the database. The target is 95 % under 1 s. The time is that of the whole `upsert_document` call in a release build, on 2026-12-23, on a virtual machine with 4 cores of an Intel Xeon at 2.1 GHz, 16 GB of memory, Linux 6.18 and ext4.

| Case | Median | 95 % under | Slowest |
| --- | --- | --- | --- |
| One sentence changed, 999 moved | 45 ms | 51 ms | 54 ms |
| The same, all text on one line | 43 ms | 46 ms | 47 ms |
| Every sentence changed | 231 ms | 310 ms | 377 ms |
| The same, all text on one line | 210 ms | 300 ms | 327 ms |
| Document without linked sentences | 2 ms | | |

Marking a removal takes under 9 ms for 95 % of the runs. To repeat it: `cargo test --release -p lumen-store --lib marking_a_document -- --ignored --nocapture`.
