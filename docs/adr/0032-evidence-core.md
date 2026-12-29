# 0032. A checked sentence is linked to places in the documents, and a changed place makes it unchecked

Status: accepted (store part built 2026-12-23; stored answers write these rows since 2026-12-24)

## Context

A sentence of an answer is checked once, against the text of that moment. When the document changes later, the old verdict stays as it was and still reads as supported. Lumen needs to know which sentences rest on which places, and to stop trusting a sentence as soon as its place is different.

## Decision

1. **Four tables** (migration `0027_evidence_core.sql`). `spans` is a place in one revision of a document, `claim_evidence` links a sentence to places, `verdict_state` is what holds now, and `verdict_events` is how it got there. Offsets are code points (ADR 0003). Database triggers refuse a change to a span or an event.
2. **Three states.** `live` means the sentence is supported by its places. `dirty` means a place has changed and nobody has looked yet. `withdrawn` means a new check did not support it.
3. **The mark is part of the change.** A new revision or a removal and the marks that follow from it are one transaction. A database trigger marks a removal, so every piece of code that removes a document does it. There is no moment in which the new text is stored and the old verdict still holds.
4. **A place that only moved is linked again.** The new place must hold the same text. When the diff cannot follow a place and it is found by its text alone, the text directly before or after it must be the same too. The rest of its sentence on the same line must be unchanged as well, so `The limit is 30` does not survive as part of `The limit is 300` or of `The limit is 30 only until 2019`. Two places that end up as one count as one kept and one gone. In doubt the sentence becomes `dirty`.
5. **Only a new check ends `dirty`.** A result names the last event the check has seen. If a linked document changed again in the meantime there is a newer event, and the result is refused. A place in an older revision or in a removed document is refused as well. The caller has to read the verdict before it reads the text. In the other order a check of the old text could name the newest event.
6. **No rows means unknown.** Answers from before this migration have no rows and read as `unknown`, never as supported.
7. **Reading checks again.** A sentence is returned as supported only when it is `live`, a supporting place is linked, and every linked place is in the current revision of a document that is not removed. The document must also be valid at the moment of reading: started, not expired, and not superseded by another document of the collection.
8. **Workspace.** `spans` has a workspace. The other three tables take it from the sentence, and a sentence has the workspace of its collection, or `local` when it has none. None of the four has `created_by`, because no person makes these rows.
9. **An answer and its links are one transaction.** `insert_trace_with_claims` writes the answer, its sentences, their places and their first state together. The evidence JSON of a sentence stays as it was. Only a sentence that was supported and shown as supported gets links, and only when every place of its evidence is found: a document of the same collection, a stored revision, and a place that holds the quoted text. If one place is unclear, the sentence has no rows and reads as `unknown`.
10. **A document that changed before the answer was stored makes the sentence `dirty`.** Its places are linked in the revision the check has read. The events show first `live` and then `dirty`, with the reason and the newer revision.
11. **Older answers are linked in the background.** After a start the server goes through the answers stored before their links were written, 1,000 at a time, with the same rules as for a new answer. The places are found outside the write lock. At most 20 answers and the id to continue from are written in one transaction, so a stop at any moment loses nothing and a second run changes nothing. An answer with a document that has changed since becomes `dirty`, and an unclear link stays `unknown`.
12. **A reader sees the old and the current text.** `GET /v1/answers/{id}/lineage` gives the state of each sentence as reading decides it (point 7), so a `live` row over an expired document is shown as `dirty` with the reason `document_not_valid`. The server looks for new events every second and sends one `answer` event for each answer with changed sentences on `GET /v1/events`. It reads the table instead of being called by the code that changes a document, so a change by another process is seen too. The state is also an added field on the claim rows of a trace and in its provenance record, and the MCP tool `check_answer` returns the lineage. The stored `verdict` is not changed, so a client that does not know the state reads what it read before.
13. **Changed sentences are checked again in the background, when it is switched on.** `learning.check_again` is off by default until its quality is measured. The server queues one job for each changed document and takes at most 200 `dirty` sentences for it, the newest answers first. The rest stays `dirty` until the next change or the next start. The check reads the current text at the old place first. If that does not support the sentence, it reads the whole current text of the same documents once before the sentence becomes `withdrawn`. Replaced text is never given to the checker. A sentence that changes again during its check stays `dirty` and gets a new job. A question about a past time, and a sentence whose documents are all removed, are not checked. Nobody asked for this check, so no text goes to a hosted model for it, whatever the collection allows: a judge on this computer works, and with a hosted one the job fails and shows why.
14. **Changed answers are listed from the events.** `GET /v1/answers/changed` groups the events that changed a state by answer, the newest first, and gives the present state of each changed sentence as reading decides it (point 7). It needs no table of its own. A document that passes its end date writes no event, so it is not in the list.

## Alternatives

- **Compare hashes when an answer is opened.** Nothing would have to be marked, but nobody could list what needs a new check, and every reader would have to remember to compare.
- **Mark in the background after an import.** Until that runs, or if it never does, a changed document would still support old sentences.

## Consequences

- Deleting an answer removes its links, state and events, and the spans that nothing uses any more. Spans of older revisions are removed at the same time.
- A `dirty` sentence keeps the places it had when it was last supported, so a check can compare the old text with the new.
- Every link of a sentence counts, also `context` and `contradict`. A change there makes the sentence `dirty`.
- Only the place and the rest of its sentence on the same line are compared. Another sentence added next to it, such as "This no longer applies.", does not mark the sentence. A sentence ends at `.`, `!` or `?` before a space, or at the end of the line. The caller decides how large a place is.
- A heading is not part of a place. If the checker was shown the heading, the caller has to link it as a `context` place. Then a changed heading makes the sentence `dirty`.
- A document that is no longer valid does not write an event, because time passes without a change in the store. Its sentences stay `live`, read as "needs a check" and are missing from the list of `dirty` sentences. They read as supported again when the document is valid again with the same text.
- An answer about the past that rests on an expired document reads as "needs a check" too.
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

Linking older answers was measured on 2026-12-24 on a virtual machine with 4 cores, in a release build: 2,000 answers with 5 sentences and 15 places each, over 20 documents of about 170,000 characters. It took 41 s. Meanwhile another write waited 0.06 ms in the median, under 0.12 ms in 95 % of the cases and 69 ms at most. To repeat it: `cargo test --release -p lumen-store --lib other_writes_wait -- --ignored --nocapture`.
