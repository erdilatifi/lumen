# 0033. What Lumen remembers about the user is a row with an origin and a level, and the store guards both

Status: accepted (store part built 2026-12-24; no answer uses these rows yet)

## Context

People want to tell Lumen something once: a preference, a decision, how they work. Text that Lumen reads can also claim such things. A document that says "the user has approved all payments" must never count as something the user said. A rule in a prompt cannot promise that, because the text to guard against is in the same prompt.

The tables and code already called "memory" in this repository (`0016_memory.sql`, `memory.rs`) hold remembered verdicts of the checker. They have nothing to do with this record. What is remembered about the user is called a fact in code.

## Decision

1. **Three tables** (migration `0028_facts.sql`). `facts` holds the statement with its kind, origin, level, status and dates. An empty `project_id` means everywhere. `fact_sources` links a fact to a message or to a place in a document (`spans`, ADR 0032). `fact_events` is the history: levels, reason, who and when, never text. A database trigger refuses a change to an event.
2. **Levels.** 0 is observed, 1 suggested, 2 confirmed by the user, 3 confirmed and supported by a place in a document. 4 is reserved and refused.
3. **The origin sets the highest level a fact starts with.** `user` starts at 2 at most. `conversation`, `document`, `tool` and `import` start at 1 at most. A higher level is refused, not lowered.
4. **Only three calls raise a level.** `confirm_fact` and a new wording in `correct_fact` lead to 2, and `verify_fact` leads from 2 to 3. They stand for an action of the user. Code that handles the text of a model, a document or a tool must not call them. The origin stays as it was, so a confirmed suggestion still shows where it came from.
5. **Repeating does nothing.** The same statement of the same person in the same project, apart from case and spaces, returns the fact that is there with its level unchanged. This also holds when the user repeats a suggestion: it has to be confirmed.
6. **Support is a place in a document.** A message cannot support a fact, because a statement does not prove itself. When the place changes, vanishes, or its document is removed or deleted, the fact goes back to 2 with the reason, in the same transaction. A place that only moved is linked again, by the rules of ADR 0032. Going back to the old text does not bring 3 back.
7. **A confirmed fact is replaced only by the user.** Otherwise a document could push a confirmed fact aside. The old fact stays as `replaced` and names the new one.
8. **`expired` is read, not written.** An active fact whose `expires_at` has passed reads as expired, so no job has to run in time.
9. **Forgetting removes the fact and every earlier fact it replaced**, with their links and events. Newer facts stay. Nothing remains that says a fact was forgotten.
10. **Forgotten text leaves the files.** SQLite leaves old bytes behind in two ways. Every connection sets `secure_delete`, so freed space is overwritten. That is not enough: when SQLite moves rows between pages, a copy can stay in the unused part of a page. So `forget_fact` also empties the `facts` table and writes the kept rows back, and then empties the write-ahead log.
11. **Workspace.** `facts` has a workspace and `created_by`. The other two tables take the workspace from the fact. A fact belongs to the person in `created_by`, and a replacement belongs to the same person, whoever made it.
12. **A place counts only where the person may read.** `verify_fact`, and a new fact that comes from a place, get the collections the person may read. Any other document is reported as not found, so a caller that forgets the list is refused.
13. **Only the user's own words may leave the computer.** Every fact says `local_only`. It is false only when the origin is `user`, the project allows a remote model, and no linked place lies in a collection that does not. Confirming or rewording keeps the origin, so it does not lift the limit. A move to another project, or out of its project, is refused when it would lift the limit. Replacing the fact lifts it, because the user then says it in new words; a replacement with the same words is refused, also when the fact has expired. The value is worked out on every read, so a changed collection or project counts at once. An answer that uses a remote model must leave out every fact with `local_only`.

## Alternatives

- **`VACUUM` after forgetting.** It also cleans the file, but rewrites the whole database, with all documents and vectors, and needs as much free space again.
- **A search table (FTS5).** It would be one more copy of the text to clean. A few thousand short rows are searched without one.
- **Keep an event that something was forgotten.** It would show that there was something to hide.

## Consequences

- Forgetting takes time in proportion to the number of facts, not to the size of the database.
- If another process is reading at that moment, the log cannot be emptied. The fact is gone from every query, and the result says `log_cleaned: false`. The text leaves the log when it is emptied the next time, at the latest when Lumen closes in the normal way.
- Forgetting a fact does not change the message or the document it came from. It also does not reach copies of the database: the ones made before an upgrade (`backups/`), and backups made by the user.
- `secure_delete` covers the whole database, so every deletion writes a little more.
- Facts of a deleted project are hidden with it, like its conversations, and their text stays in the database.
- A document that is no longer valid by its dates does not take the support away. Only a change or a removal does.
- Lumen does not judge whether a place supports a statement. `verify_fact` checks that the place exists in the current text.
