# 0031. A source is a place that stays connected, and a deleted file leaves search at once

Status: accepted (store part built 2026-12-23; folder scanner, routes and the Knowledge screen built 2026-12-23; check in the background built 2026-12-27)

## Context

An import reads files once. It adds and changes documents, and it never notices that a file is gone, so Lumen keeps answering from a file the user has deleted. A folder, a repository or a web page that stays connected needs a memory of what was there the last time.

## Decision

1. **Three tables** (migration `0026_sources.sql`). `sources` is a place with its rules, `source_items` is every path seen in it, and `sync_runs` is one row per check with its counts. `source_items` is not a history: it is one row per path, which changes, moves and goes. It is named by its source and path, so it has no `id`, `created_by` or dates of its own. `sync_runs` gets its end and its counts later, and has a start and an end in place of the usual dates. Both take the workspace and `created_by` from their source. ADR 0027 names these exceptions.
2. **A sync has four steps.** `start_sync` opens a run and ends an older one that was cut off. `apply_listing` gets the full list of files, applies renames and deletions, and answers with the paths to read. Each of these paths is saved as `waiting` before its import begins. The caller imports those and calls `record_item` for each. `finish_sync` closes the run. A file counts as read only after `record_item`, so a sync that is cut off reads the rest again. A database trigger links a new document to its waiting path in the transaction that stores the document, so a file that is deleted after a cut-off import is still found and removed.
3. **A deleted file leaves search in the same transaction.** `documents.removed_at` is set and the chunks move to `chunk_revisions`. Search results are looked up in `chunks`, so no search finds them from then on, even if Lumen stops right after. `Engine::forget_removed` then clears the entries from the keyword and vector index. It looks at every old and new chunk of the document, so it also clears what a stop in the middle of an import has left. It can run again at any time.
4. **Its revisions stay.** Old answers still show their sources, and a question about an earlier date still finds the document. A file that comes back is the same document.
5. **A folder that cannot be reached deletes nothing.** The caller ends the run with `source_not_reachable`. Only the status of the source changes. A folder inside the source that cannot be read is named in the listing, and its files are kept and marked as failed. When the top folder itself is named, every file is kept.
   An empty listing is refused when the source had files, because a drive that is not mounted looks the same. `apply_emptied` is for a caller that knows the files were deleted.
6. **A rename keeps the document.** When a new path has the hash of exactly one missing item, that item and its document move to the new path. With two missing items of the same hash, or when another document already has the new name, the file is a new one.
7. **Only a source that can sync counts.** Every step needs a project that is not deleted and can write to the collection. A source without that changes nothing, and it does not keep a document in search. When it can sync again, it reads what was removed in the meantime.
8. **Trust is stored, not used.** `mine` or `others` says who wrote the content. `others` is the default.
9. **No password in a location.** The address of a repository or a web page is refused when it has a password, or a user name in an `http` address. The error does not repeat the address.
10. **Deleting a source keeps what others hold.** Documents that only this source holds leave search the same way as deleted files. A document that another source still lists stays. Revisions stay, and nothing on the disk is touched.
11. **The scanner leaves out what should not be read, and says so.** `.env` files, private keys, password files, browser profiles, system folders, empty files, unknown formats and files over the size limit are recorded as skipped with a reason. Links are never followed. A link that leads outside the folder is listed as skipped. Hidden files, build folders and files named in a `.gitignore` inside the folder are left out without a note.
12. **Reading goes in batches, newest files first.** The first batch has 100 files and the next ones 400. A batch can be searched as soon as it is done.
13. **A partly read or skipped file is tried again at every sync.** Only a file that was read in full and has not changed is left alone.
14. **Reading continues by itself after a restart.** The server checks every folder again whose last run did not end. When the last three runs since the last complete one recorded no file, it waits for the user, so a file that stops Lumen cannot do so at every start.
15. **One file can be tried again alone.** The folder is listed, so the rules of point 11 hold, but only that file is read, and the time of the last check stays. If the last run did not end, the folder is not reachable or the file is not there any more, the whole folder is checked instead, because only that finds changes and deletions.
16. **Every folder is checked in the background.** This happens at the start of the server and every four hours. The check reads the whole content of every file to compare it, so it also finds a change that kept the size and the time. A check that the user asks for trusts size and time and is quicker. A file that was written in the last few seconds waits for the next background check. The background check gives way to the user, a battery and low memory, and it can be paused.
17. **Both checks are one piece of code where it matters.** They share the lock of the source, the names of documents, the listing with its rename rules, and the reader. A background check waits while the folder is read. A check that the user asks for during a background check starts no second run.

## Alternatives

- **Delete the document row.** Old answers would lose their sources, and a folder that was missing by mistake would cost its history.
- **Filter removed documents in every search.** The entries would still take places in the top results, and every new query would have to remember the filter.

## Consequences

- A drive that is not mounted is noticed when nothing at all is listed, or, on macOS and Linux, when the folder is on another drive than at the last check and most of the known files are missing. The number of the drive is kept in `app_settings`, because the system may give a drive a new number after a restart, and then the files are still there. On Windows a folder with a missing volume cannot be opened at all. A folder that moved to another drive and lost most of its files stays "not reachable" until it is connected again. An empty folder that had files looks the same, so a folder that was really emptied stays "not reachable" until it is removed. After `apply_emptied` nothing is lost for good, but the files have to be indexed again when they come back.
- One source must not be imported twice at the same time. An import that still runs after a newer sync has removed its file can bring the document back. The server runs one sync per source, and the check in the background takes the same lock.
- The name of a document must be unique in its collection. Two sources in one collection need different prefixes, or they write to the same document. The scanner uses the folder name and adds a number when it is taken. Folders that overlap in one collection are refused. A document stays in search while another source that can sync still lists it.
- With the pipeline setting `chunker.context`, the old file name stays in the indexed text of a renamed file until its content changes.
- A file that fails or is skipped keeps the last text that was read. It is not a deleted file.
- For a file that was deleted and came back, a question about the time in between finds it.
- Progress is kept in memory. After a restart it starts again with the files that are left. A folder whose reading ended with an error is shown as stopped with the reason until the next start or until the user continues it.
- The time in the estimate counts reading, splitting, embedding and writing, measured on a few files of the folder. Writing is measured in an index in the temporary folder of the system, which is deleted at once. For 5,001 short files on a 4-core Linux machine with a very fast embedder it said 5 to 14 seconds, and reading took 10. A disk that is slower than that one, or Qdrant, takes longer than the estimate says.
- `watch`, `include` and `exclude` are stored and not used yet. Every connected folder is checked in the background. No file system events are used, so a change is found at the next check and not at once.
