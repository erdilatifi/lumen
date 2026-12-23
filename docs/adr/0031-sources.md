# 0031. A source is a place that stays connected, and a deleted file leaves search at once

Status: accepted (store part built 2026-12-23; folder scanner, routes and the Knowledge screen built 2026-12-23)

## Context

An import reads files once. It adds and changes documents, and it never notices that a file is gone, so Lumen keeps answering from a file the user has deleted. A folder, a repository or a web page that stays connected needs a memory of what was there the last time.

## Decision

1. **Three tables** (migration `0026_sources.sql`). `sources` is a place with its rules, `source_items` is every path seen in it, and `sync_runs` is one row per check with its counts. `source_items` and `sync_runs` take the workspace from their source, as ADR 0027 allows.
2. **A sync has four steps.** `start_sync` opens a run and ends an older one that was cut off. `apply_listing` gets the full list of files, applies renames and deletions, and answers with the paths to read. The caller imports those and calls `record_item` for each. `finish_sync` closes the run. A file counts as read only after `record_item`, so a sync that is cut off reads the rest again.
3. **A deleted file leaves search in the same transaction.** `documents.removed_at` is set and the chunks move to `chunk_revisions`. Search results are looked up in `chunks`, so no search finds them from then on, even if Lumen stops right after. `Engine::forget_removed` then clears the entries from the keyword and vector index. It can run again at any time.
4. **Its revisions stay.** Old answers still show their sources, and a question about an earlier date still finds the document. A file that comes back is the same document.
5. **A folder that cannot be reached deletes nothing.** The caller ends the run with `source_not_reachable`. Only the status of the source changes. A folder inside the source that cannot be read is named in the listing, and its files are kept and marked as failed.
6. **A rename keeps the document.** When a new path has the hash of exactly one missing item, that item and its document move to the new path. With two missing items of the same hash, or when another document already has the new name, the file is a new one.
7. **Trust is stored, not used.** `mine` or `others` says who wrote the content. `others` is the default.
8. **No password in a location.** The address of a repository or a web page is refused when it has a password, or a user name in an `http` address. The error does not repeat the address.
9. **Deleting a source keeps what others hold.** Documents that only this source holds leave search the same way as deleted files. A document that another source still lists stays. Revisions stay, and nothing on the disk is touched.
10. **The scanner leaves out what should not be read, and says so.** `.env` files, private keys, password files, browser profiles, system folders, empty files, unknown formats and files over the size limit are recorded as skipped with a reason. Links are never followed. A link that leads outside the folder is listed as skipped. Hidden files, build folders and files named in a `.gitignore` inside the folder are left out without a note.
11. **An empty folder that had files is not reachable.** It looks the same as a drive that is not mounted, so nothing is deleted.
12. **Reading goes in batches, newest files first.** The first batch has 100 files and the next ones 400. A batch can be searched as soon as it is done.
13. **A partly read or skipped file is tried again at every sync.** Only a file that was read in full and has not changed is left alone.

## Alternatives

- **Delete the document row.** Old answers would lose their sources, and a folder that was missing by mistake would cost its history.
- **Filter removed documents in every search.** The entries would still take places in the top results, and every new query would have to remember the filter.

## Consequences

- For the store, an empty listing means that every file was deleted. The folder scanner never sends one for a folder that had files, so a folder that was really emptied is shown as not reachable until it is removed.
- The name of a document must be unique in its collection. Two sources in one collection need different prefixes, or they write to the same document. The scanner uses the folder name and adds a number when it is taken. Folders that overlap in one collection are refused. A document stays in search while another source still lists it.
- With the pipeline setting `chunker.context`, the old file name stays in the indexed text of a renamed file until its content changes.
- A file that fails or is skipped keeps the last text that was read. It is not a deleted file.
- For a file that was deleted and came back, a question about the time in between finds it.
- Progress is kept in memory. After a restart a folder that was being read is shown as stopped, and the user continues it.
- The time in the estimate counts reading, splitting and embedding, measured on a few files of the folder. It does not count writing the indexes, about 2 ms per file on a 4-core Linux machine, so with a very fast embedder it is too low.
- `watch`, `include` and `exclude` are stored. Neither the store nor the scanner acts on them yet.
