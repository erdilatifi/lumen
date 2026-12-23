# 0032. A checked sentence is linked to places in the documents, and a changed place makes it unchecked

Status: accepted (store part built 2026-12-23; no answer writes these rows yet)

## Context

A sentence of an answer is checked once, against the text of that moment. When the document changes later, the old verdict stays as it was and still reads as supported. Lumen needs to know which sentences rest on which places, and to stop trusting a sentence as soon as its place is different.

## Decision

1. **Four tables** (migration `0027_evidence_core.sql`). `spans` is a place in one revision of a document, `claim_evidence` links a sentence to places, `verdict_state` is what holds now, and `verdict_events` is how it got there. Offsets are code points (ADR 0003). Database triggers refuse a change to a span or an event.
2. **Three states.** `live` means the sentence is supported by its places. `dirty` means a place has changed and nobody has looked yet. `withdrawn` means a new check did not support it.
3. **The mark is part of the change.** A new revision or a removal and the marks that follow from it are one transaction. There is no moment in which the new text is stored and the old verdict still holds.
4. **A place that only moved is linked again.** The new place must hold the same text. When the diff cannot follow a place and it is found by its text alone, the text directly before or after it must be the same too. In doubt the sentence becomes `dirty`.
5. **Only a new check ends `dirty`.** A result names the last event the check has seen. If the document changed again in the meantime there is a newer event, and the result is refused. A place in an older revision or in a removed document is refused as well.
6. **No rows means unknown.** Answers from before this migration have no rows and read as `unknown`, never as supported.
7. **Reading checks again.** A sentence is returned as supported only when it is `live`, a supporting place is linked, and every linked place is in the current revision of a document that is not removed.
8. **Workspace.** `spans` has a workspace. The other three tables take it from the sentence, and a sentence has the workspace of its collection, or `local` when it has none. None of the four has `created_by`, because no person makes these rows.

## Alternatives

- **Compare hashes when an answer is opened.** Nothing would have to be marked, but nobody could list what needs a new check, and every reader would have to remember to compare.
- **Mark in the background after an import.** Until that runs, or if it never does, a changed document would still support old sentences.

## Consequences

- Deleting an answer removes its links, state and events, and the spans that nothing uses any more. Spans of older revisions are removed at the same time.
- Every link of a sentence counts, also `context` and `contradict`. A change there makes the sentence `dirty`.
- Only the place itself is compared. Text added around it, such as "this no longer applies:", does not mark the sentence. The caller decides how large a place is.
- Going back to the old text does not bring `live` back. A check has to do that.
- Nothing deletes a document row today. Code that does must mark its sentences as removed first.
