# HTTP API, OpenAI and MCP

`lumen serve` answers on `http://127.0.0.1:7700`. The full schema is at `/openapi.json` (also `lumen openapi`). Errors are RFC 7807 problem details.

## Authentication

With no API keys and `LUMEN_REQUIRE_AUTH` unset, the API needs no key but answers only requests whose `Host` is a loopback name. Once a key exists, or `LUMEN_REQUIRE_AUTH=true` is set, every `/v1/*` and `/mcp` request needs `Authorization: Bearer <key>`. Creating a key, saying yes to an action and undoing one need a key or the start secret even before that, so make the first key with `lumen key create`. See [Security model](security.md).

```
lumen key create ci
curl -H "Authorization: Bearer $LUMEN_KEY" http://127.0.0.1:7700/v1/collections
```

A program that starts Lumen for itself can also close the API to every other program on the machine. `lumen serve --secret-stdin` reads one line from standard input, 32 to 256 printable ASCII characters without spaces, and then every `/v1/*` and `/mcp` request needs `Authorization: Bearer <that secret>` or an API key, even while no key exists. The secret acts as the owner, lasts until the server stops and is not written to disk. It is taken only from standard input, because other programs can read a command line, and only from the `Authorization` header, never from the address. Make a new random one for each start:

```
secret=$(openssl rand -hex 32)
printf '%s\n' "$secret" | lumen serve --secret-stdin &
curl -H "Authorization: Bearer $secret" http://127.0.0.1:7700/v1/collections
```

`/health`, `/ready`, `/metrics` and `/openapi.json` are open. A body that is not valid JSON, or that misses a required field, is also answered as problem details (`400` or `422`).

Keys carry read groups (`lumen key create hr-bot --groups hr`, or `"groups"` in `POST /v1/keys`), and collections list the groups that may read them (`lumen collection groups <name> hr`). A collection with no groups is open to every key. A key outside a collection's groups gets `404` for it on every route below, as if it did not exist. Each key also has a role, `reader`, `editor` or `admin` (`"role"` in `POST /v1/keys`); a write the role does not allow answers `403` (ADR 0018).

## Routes

| Route | What |
| --- | --- |
| `GET, POST /v1/collections` | List or create collections. |
| `GET, PATCH, DELETE /v1/collections/{id}` | Read a collection, or change its LLM policy or default index. `{id}` takes an id or a name. `DELETE` removes the collection with Lumen's copies of its files and its search indexes, and answers `204`. The original files stay where they are. Answers that used the files stay in their conversations and are marked for a new check. It is a `409` while files of the collection are being read, or when more than one project uses it. Needs the owner or an admin key that may use the collection. |
| `POST /v1/collections/{id}/erase-removed` | Admin key. Erase the stored text of documents that are no longer in the collection. The reply says what is still kept and where. |
| `GET, POST /v1/projects`, `GET, PATCH, DELETE /v1/projects/{id}` | Projects: `name`, `goal`, `instructions`, `llm_policy`, `default_connection_id` and `status` (`active` or `archived`). `POST` and `PATCH` refuse a field they do not know with `422`, and a change without any field changes nothing. A deleted project takes its conversations and the record of its actions with it and leaves its collections; its text stays stored until the project is erased. In an archived project no action starts, and an undo answers `409` until the project is active again. The project `default` is always there. An imported project has `instructions_held` and `goal_held` set: that text is not sent to a model until a `PATCH` with `accept_imported` or a new text replaces it. |
| `GET /v1/deleted-projects`, `GET /v1/projects/{id}/erase-preview`, `POST /v1/projects/{id}/erase` | Remove a project and its text for good (admin keys that see every collection; erasing also needs the caller to show who it is). The preview counts what goes, names the collections only this project uses, those that stay, and the backups that still hold the text; restoring one brings the project back. `POST` takes the project `name`, the `seen` value of the preview and the `collections` to erase with it; it answers `409` and erases nothing if the project changed since. It removes conversations, results, facts, actions with their saved copies, answer records and the chosen collections, never your own folders. Values calculated from reviewed labels, such as thresholds, may stay: they hold no text. If it is interrupted, the next start finishes it. |
| `GET /v1/projects/{id}/export`, `POST /v1/projects/import` | Move a project to another computer as one JSON file, for a caller who sees everything. The answer of an export lists what is left out. An import makes a new project with local models only and starts one indexing job per set of documents. It keeps a mark until the next start of Lumen, which reads the imported documents once more, also when the job ended well. If a job cannot start, the answer is still a success without it, and the next start indexes the documents. |
| `GET, POST /v1/projects/{id}/collections`, `PUT, DELETE /v1/projects/{id}/collections/{collection}` | The collections a project uses. The list has `collections`, those you may read, and `hidden`, how many more are linked. `POST` makes a new one for this project only from a `display_name` and an optional `llm_policy` (that of the project when left out). `PUT` links one with `{"access": "read" or "write"}`; `DELETE` removes the link, not the collection. |
| `DELETE /v1/projects/{id}/hidden-collections` | Remove the links to all collections you may not read. The collections stay. |
| `GET, POST /v1/projects/{id}/repositories`, `GET, DELETE /v1/repositories/{id}` | Git checkouts on this computer that belong to a project. Admin only, and adding also needs the caller to show who it is. `POST` takes the full `path` of a folder in the checkout and `main_branch` (the checked out branch when left out). `GET` of one repository also lists the confirmed commands and the commands found in it. `DELETE` forgets it and leaves the folder alone. |
| `POST /v1/repositories/{id}/commands`, `DELETE /v1/repositories/{id}/commands/{command}` | Confirm a command as `{"argv": ["cargo", "test"]}`, or withdraw it. A command found in the repository is only a suggestion until it is confirmed. Confirming needs the caller to show who it is. |
| `GET /v1/projects/{id}/task-copies`, `DELETE /v1/projects/{id}/task-copies/{task}` | The working copies agent tasks left on the disk, with their sizes. Admin only. `DELETE` removes a copy when nothing in it would be lost. Otherwise it keeps the copy and names the files and commits that are only there; `?with_work=true` removes those too and needs the caller to show who it is. A copy whose task still runs answers 409. |
| `GET, POST /v1/conversations` | List or start conversations. The list is last changed first; `?project_id=`, `?q=` (part of the title), `?status=` and `?limit=` (default 100, at most 1000) narrow it. `POST` takes `title` and `project_id`. Without `project_id` it uses the default project, which only the owner and keys in group `*` may use; every other key must name a project. It refuses a field it does not know with `422`. |
| `GET, PATCH, DELETE /v1/conversations/{id}` | Read a conversation, change its `title` (at most 200 characters) or `status`, or delete it. `PATCH` refuses a field it does not know with `422`, and a change without any field changes nothing. |
| `GET /v1/conversations/{id}/messages` | Every message in the order it was added ([below](#projects-and-conversations)). |
| `GET /v1/outputs`, `GET, DELETE /v1/outputs/{id}` | Saved results of a project: a document, a table, a checklist or code. The list is last changed first; `?project_id=` (the default project when left out) and `?conversation_id=` narrow it. Reading one gives its newest text, the sources its markers point to, and a `notice` when the text is not checked or only partly checked. |
| `POST /v1/outputs` | A new result with a `kind` and a `title`, from a finished answer (`message_id`) or from `content`. An answer's text, checked state and model rule are taken by the server, and the result goes into the project of its conversation. Saving the same answer twice gives the same result. |
| `GET, POST /v1/outputs/{id}/versions`, `GET /v1/outputs/{id}/versions/{version}` | Every version of a result, oldest first. `checked` says whether its text was checked against files (`checked`, `partly_checked` or `not_checked`; a changed text is `not_checked`), and `llm_policy` is the strictest rule of what it was made from. `POST` adds one from `content` (at most 1 MB) or from an answer (`message_id`), with `after`, the id of the version it was made from; `409` when a newer one was added in the meantime. |
| `POST /v1/outputs/{id}/preview` | How the newest text would change if the answer `message_id` became the next version. Nothing is written. |
| `POST /v1/outputs/{id}/versions/{version}/restore` | Adds a copy of an earlier version as the newest one. No version is lost. |
| `GET /v1/outputs/{id}/compare?from=&to=` | Every line of two versions, marked `same`, `added` or `removed`. |
| `GET /v1/outputs/{id}/export?format=` | The result as a file: `markdown`, `word`, or `csv` for a table or a checklist. Each lists the sources, and the last line says whether the text was checked. `?version=` picks an earlier one. |
| `GET /v1/outputs/{id}/lineage?version=` | For each sentence of a result, whether the evidence of the answer it was taken from still holds: `live`, `dirty`, `withdrawn` or `unknown`, with its places. A sentence keeps its state when you move it, delete others or copy it into another result of the project. A sentence you wrote or changed is `edited`: it was not checked. A sentence that is as it was made but has no checked source is `not_checked`. Only `live` means supported. |
| `GET /v1/search` | Search files, conversations and results at once with `?q=`; `?project_id=` keeps to one project and `?limit=` sets how many of each kind (default 8, at most 50) ([below](#search)). |
| `GET, POST /v1/facts` | What Lumen remembers about you ([below](#facts)). The list is last changed first; `?project_id=` or `?everywhere=true`, `?kind=`, `?level=`, `?origin=`, `?status=` and `?q=` (part of the statement) narrow it. `POST` takes `statement` (at most 2,000 characters), `kind`, `project_id`, `origin`, `valid_from` and `expires_at`. It answers `201`, or `200` with the fact that is there when the same statement is remembered already. |
| `PATCH, DELETE /v1/facts/{id}` | Correct a fact in place, or forget it. `DELETE` also removes every earlier fact it replaced, and answers with their `ids`, `log_cleaned` and `answers`, how many answers in conversations used them. Those answers may still say it in other words. |
| `POST /v1/facts/{id}/confirm`, `POST /v1/facts/{id}/replace` | Confirm a suggestion, or put a new `statement` in the place of an old one, which stays in the list as `replaced`. |
| `POST /v1/facts/{id}/verify`, `GET /v1/facts/{id}/history` | Support a confirmed fact with a place in a document (`document_id`, `revision`, `start`, `end`), which gives level 3 only when the local checker finds that the place supports the statement, and read every change of level with its reason. |
| `POST /v1/facts/import` | Take over a memory export from another assistant: `text` (1 to 500 lines) and optionally `project_id`. Each line becomes a suggestion with the origin `import`, so nothing is used before you confirm it. Lines that look like a password, key, card or ID number are left out and listed by their number in `left_out`. |
| `GET /v1/facts/export` | Every fact you may use, with the replaced ones, as a JSON file. |
| `GET /v1/starters` | The tasks on the home screen, with the fields each one asks for. They are read from `configs/starters/*.yaml`. |
| `POST /v1/starters/{id}/run` | Runs one with `fields`, `document_ids` and `project_id`, and saves the result. `notes` says what to know about it, for example that only the start of a long file was read. `503` when no AI model is connected. |
| `POST /v1/outputs/{id}/revise` | Lets the AI model change a result: `request` says how, `after` is the version it starts from. The change is a new version; earlier ones stay. The model must be allowed by the project, by its collections and by the `llm_policy` of the version; else `403`. |
| `POST /v1/collections/{id}/ingest` | Ingest `{"source": "<path, git URL or page>"}` or `{"urls": [...]}`. Returns a job. |
| `POST /v1/collections/{id}/upload` | Ingest files sent in the body as text or base64 (48 MB per request). |
| `GET /v1/collections/{id}/documents`, `/indexes`, `/gaps` | Documents, indexes, and clusters of questions the collection answered weakly. |
| `GET, POST /v1/sources` | The folders connected to a collection (`?collection=`), or connect one: `{"collection", "location"}`. Lumen starts reading at once, newest files first, and files can be found while the rest is read. Only an admin sees `location`. |
| `POST /v1/sources/estimate` | What connecting a folder would read, with the same body: files, bytes, the seconds expected from a sample read on this computer, and what is left out and why, also hidden files, folders of built or downloaded files and what a `.gitignore` file leaves out. Adds nothing. |
| `GET, DELETE /v1/sources/{id}` | One folder: its `state` (`reading`, `ready`, `stopped`, `not_reachable`), progress and counts. Deleting it takes its documents out of search; the files on disk stay. |
| `GET /v1/sources/{id}/files?state=` | Files that are `partial`, `skipped` or `failed`, each with its reason. `offset` and `limit` page (50 by default, at most 200). |
| `GET, PUT /v1/background` | Whether background work is paused: `{"paused": false}`. Lumen checks every folder for changes at its start and every four hours, and waits while the computer runs on battery or is short of memory. Needs an admin of every group. |
| `POST /v1/sources/{id}/sync` | Check the folder again. New, changed and unread files are read. With `?path=` only that file is read, unless the whole folder has to be checked first. Reading that Lumen's end cut off continues at the next start. Connecting, estimating, checking and deleting need the admin role. |
| `GET /v1/documents/{id}`, `/source`, `/revisions` | A document, a passage around a span (`start`, `end`, `revision`), its revisions. |
| `GET /v1/jobs`, `/v1/jobs/{id}` | Ingest jobs and their progress. |
| `GET /v1/answers/changed` | The stored answers with sentences whose state has changed ([below](#is-an-old-answer-still-true)). |
| `GET /v1/answers/{id}/lineage` | For each sentence of a stored answer whether its evidence still holds ([below](#is-an-old-answer-still-true)). |
| `GET /v1/events` | Live changes as server-sent events ([below](#live-events)). |
| `POST /v1/retrieve` | Retrieval only. |
| `POST /v1/query` | A cited, checked answer as server-sent events, or as a JSON array with `"stream": false`. |
| `GET /v1/traces`, `/v1/traces/{id}` | Recorded queries and verify requests with every stage, and their claim rows. With `learning.display` on, each claim row of one trace has `calibrated`: a `state` of `shown`, `not_enough_labels` or `hidden`, and with `shown` the `percent` from 1 to 99 ([what it means](statistics.md#the-chance-that-a-claim-is-supported)). Each claim row also has a `state`: [whether the sentence still holds](#is-an-old-answer-still-true). `POST /v1/traces/{id}/promote` turns one into an eval case. |
| `GET /v1/traces/{id}/provenance` | The answer's W3C PROV-O record as JSON-LD: the document revisions it read, the retrieval, generation and checking steps. `lumen:state` of a sentence says [whether it still holds](#is-an-old-answer-still-true). |
| `POST /v1/feedback` | Record `helpful`, `wrong` or `wrong_source` on a traced answer, with an optional note. |
| `POST /v1/claims/{id}/judgements`, `GET /v1/traces/{id}/claims` | Confirm or dispute one checked claim, with a reason (`wrong_source`, `missing_evidence`, `misread`, `outdated`, `other`) and an optional "show me where" span. The claim is then queued for blind review. The second route lists a trace's claim ids with your own judgement of each. |
| `POST /v1/feedback/signals` | Record that a source of a traced answer was opened or copied: `{"trace_id", "kind": "open_source" or "copy_span", "source": "S1"}`. Stored locally; used for retrieval only when exploration is on. |
| `GET /v1/review/next`, `POST /v1/review/{item}/label` | The blind review queue: the next claim with its cited sources and no verdict or score, then the label (`supported`, `unsupported`, `contradicted`, `unsure`), whether the evidence was among the sources shown (`yes`, `partly`, `no`), an optional span and the time taken. Needs the editor role. |
| `GET /v1/review/settings`, `PUT /v1/review/settings` | The daily review budget (10 by default). Changing it needs the owner or an admin key in group `*`. |
| `GET /v1/learn`, `GET /v1/learn/artefacts` | Per collection: the shipped cut, the champion cut, the certified cut, the audit error interval and the drift alarms, and with `learning.display` on the state of the displayed chance (`display`: labels, labels waiting for a decision, whether it is shown, the reason if not, and the reliability table); and the stored artefacts with their gate reports and recent events. The fits of the displayed chance and their events are listed only with `learning.display` on. Needs the owner or an admin key in group `*`. |
| `/v1/eval-sets`, `/v1/eval-cases/{id}`, `/v1/eval-sets/{id}/reanchor` | Test sets, case edits, re-anchoring after documents change. |
| `/v1/experiments`, `/v1/calibration` | Lab results and the abstention threshold. |
| `/v1/indexes/{id}/chunks`, `/vectors`, `/projection`, `/embed` | Index contents for the Observatory and the lab. |
| `GET /v1/backup`, `POST /v1/backup/export`, `POST, DELETE /v1/backup/restore` | The daily backup's state, a backup on request, and preparing or cancelling a restore. Admin key of every group. |
| `DELETE /v1/backup/old-copies` | Delete the copies of the data that were made before an upgrade or a restore. Admin key of every group. |
| `/v1/keys` | Create, list and revoke API keys. Needs the owner or an admin key in group `*`. |
| `/v1/audit` | Latest changes, newest first: `id`, `at` (ms), `actor` (key id or `owner`), `method`, `path`, `status`. `?limit=` (default 100, at most 1000) and `?before=<id>` page back. Needs the owner or an admin key in group `*`. |
| `GET /v1/settings`, `/v1/prompts`, `/v1/pipelines` | Server settings and available configurations. |
| `GET /v1/usage`, `GET /v1/usage/summary` | Calls, tokens and cost per model, today and this month (UTC), and the spending limits. Owner only. |
| `PUT, DELETE /v1/connections/{id}/limits/{period}` | Set or remove the spending limit of a connection per `day` or `month`; `action` is `stop` or `warn`. Owner only. |
| `GET /v1/system` | Hardware, the active profile, runtime threads and the quality settings it picked. |
| `GET, POST /v1/connections`, `PATCH, DELETE /v1/connections/{id}`, `POST /v1/connections/{id}/test` | Connections to model providers ([below](#connections)). Owner or an admin key in group `*`. |
| `GET /v1/skills`, `GET /v1/skills/{name}/file`, `PUT, DELETE /v1/skills/{name}/approval` | Skill folders: list them, read a file, approve what was shown, take an approval back. Approving needs a proven caller. Owner or an admin key in group `*`. |
| `GET /v1/projects/{id}/connections` | The connections that can be the default of a project: `id`, `label`, `provider`, `model`, `local` and `status`, without the address. A `local_only` or `ask_each_time` project gets no online one and a `no_llm` project gets none. A caller sees only connections and projects it created, or all of them with group `*`; any other project is a 404. |
| `GET, POST /v1/tool-servers`, `PATCH, DELETE /v1/tool-servers/{id}`, `PUT …/key`, `POST …/look`, `GET, POST …/sign-in`, `PUT, DELETE …/tools/{tool}` | Servers with tools of others, over the Model Context Protocol ([below](#tool-servers)). Only the owner at this computer; an admin key in group `*` can list them and nothing more. |
| `GET /v1/projects/{id}/tool-servers`, `PUT, DELETE /v1/projects/{id}/tool-servers/{server}` | The tool servers of a project. `allowed` is false when the rules of the project do not permit the server. Only the owner at this computer changes them. |
| `GET /v1/projects/{id}/models` | The models a project may use, in the order they are tried: `provider` (the value for `provider` in a query), `name`, `model` and `local`. A `local_only` or `ask_each_time` project gets no online model. Owner or an admin key in group `*`. |
| `GET /v1/local-servers` | Model servers running on this computer, found on request: Ollama (port 11434), LM Studio (1234), llama.cpp or LocalAI (8080), vLLM (8000), Jan (1337) and GPT4All (4891). Each entry has `name`, `base_url` and `models`. The name is the usual owner of the port. Lumen asks `/v1/models` on `127.0.0.1` only, follows no redirect and changes no setting. Owner or an admin key in group `*`. |
| `GET /v1/models`, `POST /v1/chat/completions` | OpenAI-compatible endpoints. |
| `POST /v1/verify` | Check an answer against passages sent with it, with no collection: a `lumen-verify/0.1` report. Needs a key (below). |
| `GET /v1/certify/items?reviewer=`, `PUT /v1/certify/labels/{reviewer}` | Blind labelling for a certification run mounted with `lumen serve --certify <run-dir>`: the items in the reviewer's own order with no verdict, score or control marker, and an atomic write of the reviewer's whole label file. Without a mounted run both answer `404 certify/no-run`; a reviewer name outside `[a-z0-9-]{1,32}` is `400 certify/invalid`. |

## Projects and conversations

A key uses the projects and conversations it made, and a key in group `*` uses all of them. Every other project or conversation answers `404`, as if it did not exist, and is left out of the lists. A conversation that another key made inside your project stays hidden too. Changes need the editor role, and changing the LLM policy of a project needs an admin.

An archived project takes nothing new: starting a conversation in it, and making or linking a collection, answer `409` until its `status` is `active` again. Its conversations count as archived, whatever their own `status` says, so `?status=active` leaves them out and `?status=archived` lists them. They can still be read, renamed and deleted, and links can still be removed.

A collection may not be looser than the project it is used in. From strict to loose the policies are `no_llm`, `local_only`, `ask_each_time` and `remote_allowed`; making or linking a looser collection answers `403`. When a project becomes stricter later, its collections keep their own policy, and inside the project the stricter of the two counts. That one is the `llm_policy` of each entry in the list of its collections. The default project uses every collection that was made without a project, and the same rule counts there. The routes that answer from a collection by its name follow the collection's own policy, not the project's, so an entry of the default project can show `local_only` for a collection that those routes may send to a hosted model.

`ask_each_time` means that a person agrees before anything is sent to a hosted provider. No request can carry that agreement yet, so until then nothing is sent and only local providers are used, as under `local_only`.

`default_connection_id` is the connection the project prefers. It must be one you made, unless you are the owner or a key in group `*`; any other id answers `404`. `null` removes it. It is stored, and answers do not use it yet.

The one who made a project can always remove a link from it, also to a collection they may not read. The list never names such a collection.

A message has a `role` (`user` or `assistant`), a `status` (`streaming`, `done`, `stopped` or `failed`), its `parts` and `trace_ids`, the recorded answers behind it that you may read. A part has a `type` and a `version`; skip a part whose type or version you do not know. `parent_id` names the message it follows. Two messages with the same `parent_id` are versions of each other: a second answer to one question, or a question that was edited and asked again. Nothing is overwritten.

A saved result follows the same rule: a key uses the results it made, in the projects it may use.

## Search

`GET /v1/search?q=beans` answers with three lists: `files`, `conversations` and `results`.

Files are found by word and by meaning, with the default index of their collection. `by_word` is `false` when a file only has a similar meaning. A collection in `words_only` could be searched only by word, because its embedding model did not load; one in `not_searched` could not be searched at all. Conversations and results are found by word: every word of the question must be in the title or the text, the last letters of a word may be missing, and accents and case do not matter. A repeated word, or one that is the start of another word of the question, counts once, and of a longer question the first 32 words are used. Of a result only the current version is searched.

Only what you may read is found, and only in active projects. An archived or deleted project hides its conversations and results, and also the files of a collection that is in no other active project. Archived and deleted conversations and deleted results are not found either. `?project_id=` with an archived project answers `409`.

`text` is a short piece of plain text around the first word found. It can hold anything a file holds, also HTML, so show it as text. A search is not recorded.

Known limits:

- Conversations and results are found through a stored index that follows every change. The first start after an upgrade from a version without it fills it in the background. A search made before that is ready waits for the rest, which can take several seconds with thousands of long conversations.
- In text without spaces between words, such as Chinese or Japanese, a word is found only at the start of a run of characters.
- The search by meaning always returns its nearest files, so a word that is in no file still shows some with `by_word` set to `false`.
- The order of the results counts how common a word is across the whole server, also in other workspaces and in archived conversations and results.
- `?limit=` can give fewer files than there are, because each collection returns at most 40 passages and a file can have several.

## Facts

A fact is something Lumen remembers about you: a `fact`, `preference`, `decision`, `instruction` or `way_of_working`. Without a `project_id` a fact counts everywhere.

An answer uses facts only when the request says `"memory": true`, which is off by default. Only facts at level 2 or higher that are valid now and hold no secret are used: at most 10 in all. First come at most 5 instructions, preferences and ways of working, whatever the question; then other facts that share a word with the question fill the rest. Among equals the project's own come first. The block holds about 4,000 characters; a fact that no longer fits is left out whole and is not listed as used. A fact that stays on this computer is given only to a model that runs here. The model gets them as data in their own block, each line starting with its kind, and the stream has a `memory` event with their ids, which is also kept on the message.

In a conversation, a message such as `Remember that ...`, `Remember this`, `Forget that ...` or `Forget this` is carried out instead of answered, and no model is called. `this` means your message before it when remembering, and the newest fact from that chat when forgetting. Only these English forms are read, and a message with a question mark is always answered. Only the exact words of a fact forget it: a part of a longer fact makes Lumen name that fact and forget nothing, and when nothing matches Lumen says so itself.

The `level` says how far a fact can be trusted: 0 observed, 1 suggested, 2 confirmed by you, 3 confirmed and supported by a document. A request cannot set it. A fact with the origin `user`, the default, starts at 2. Every other origin (`conversation`, `document`, `tool`, `import`) starts at 1, and sending it again does not raise it. Only `confirm`, a new `statement` in `PATCH`, and `replace` lead to 2. A key with the `editor` role speaks for you, so a fact it sends with the origin `user` starts at 2 as well; no tool or agent in Lumen holds such a key. Only `verify` leads to 3. The place that is checked and kept is the whole paragraph around the chosen characters, and for a list also the lines that introduce it, at most 4000 characters. The check never uses a remembered verdict. A paragraph that negates the statement or gives another number for it does not support it, also when `verify.staged` is off. Level 3 falls back to 2 by itself when the supporting place changes or goes, or its document is removed; the history says which (`place_changed`, `place_vanished` or `document_removed`).

A key uses the facts it made, and a key in group `*` uses all of them. A fact in a project the key may not use is hidden too. Every other fact answers `404`. Changes need the editor role, and every body refuses a field it does not know with `422`.

`local_only` says that a fact must not be sent to a remote model. It is `false` only for a fact with the origin `user`, when its project (if it has one) and the collection of every document it is linked to allow a remote model. Confirming or correcting a fact does not lift this. A `PATCH` that moves the fact to a place where it could be sent answers `409`, and so does `replace` with the same words.

Forgetting overwrites the text in the database files. It also replaces the words of the fact with `[forgotten]` in the chats started by whoever made the fact, only in its project when it has one: in messages, titles, and the stored answers of those chats with their checks. A fact shorter than 8 characters is removed only from the message it came from. It does not change other people's chats, answers asked outside a chat, documents, saved results, or copies of the database such as `backups/`. When another program is reading the database at that moment, `log_cleaned` is `false`: the fact is gone, and its text leaves the log file later, at the latest when Lumen is closed.

## Is an old answer still true

`GET /v1/answers/{id}/lineage` takes the `trace_id` of an answer and needs the same access as `GET /v1/traces/{id}`. Each entry of `sentences` has `sentence_index`, `sentence`, a `state`, a `reason`, `since` (milliseconds) and its `places`.

| `state` | Meaning |
| --- | --- |
| `live` | The sentence was supported and its places still hold the same text. Only this state means supported. |
| `dirty` | A place or its document changed, was removed or is no longer valid, and nobody has checked the sentence again. |
| `withdrawn` | A new check did not support the sentence. |
| `unknown` | The sentence was not supported, or its places are not known. |

`reason` is `checked`, `document_changed`, `place_changed`, `place_vanished`, `document_removed` or `document_not_valid`, and `null` for `unknown`. A place names its document, `revision`, `start` and `end`, the `text` it had when the sentence was supported, and `current` with the text there now. `current` is `null` when the place or the document is gone. A place in a collection you may not read is left out.

The same `state` is on each claim row of `GET /v1/traces/{id}`, on each sentence of its provenance record as `lumen:state`, and in the MCP tool `check_answer`. It is an added field: `verdict` keeps what the check said when the answer was written.

`GET /v1/answers/changed` lists the answers you may read that have at least one sentence whose state has changed since it was first set, the newest change first. Each entry has `answer_id`, `collection_id`, the `question`, `answered_at` and `changed_at` (milliseconds), and in `sentences` the present state of each such sentence. A sentence that was checked again and still holds is in the list as `live`. `limit` is 50 when you leave it out, and at most 200. A document that only passed its end date is not a change here; its sentences show it in the lineage.

## Live events

`GET /v1/events` stays open and sends one server-sent event for each change. Every key may listen, and it gets only the changes of collections it may read.

| Event | Data | Meaning |
| --- | --- | --- |
| `resync` | `{"type":"resync"}` | Read the present state again. It is the first event of every connection, and it is sent again when a slow listener has missed events. |
| `job` | `type`, `job_id`, `kind`, `collection_id`, `status`, `progress` | An ingest job changed. `GET /v1/jobs/{id}` has its message and report. |
| `answer` | `type`, `answer_id`, `collection_id`, `sentences` (each `sentence_index`, `state`) | The state of these sentences changed. Read `GET /v1/answers/{id}/lineage` again. |

Skip an event whose name you do not know. When more than 100 answers change at once, one `resync` is sent instead. Events are not stored or replayed: after a lost connection, connect again and read the state on `resync`. A quiet stream carries a comment line every 15 seconds. The stream ends when the server stops or the key is revoked, and a stream opened without a key ends when the server starts to require one. A stream opened with the secret of this start stays open, because that secret works while keys exist too. A change to a key's groups applies to its open streams. One key may hold 32 streams at once; the next is refused with `429`. A browser request for the stream that another site started is refused with `403`, so another page cannot use up the streams of a server without keys. A job of another process that shares the database, such as `lumen ingest` on the command line, sends no `job` event. An `answer` event is sent within about a second, also when another process changed the document.

## Checking an answer you already have

`POST /v1/verify` takes a `lumen-verify/0.1` request, an answer and the passages it was written from, and returns a verdict, reasons and evidence offsets for every sentence. The format is in `docs/verify-format.md`. The [`/verify` page](verify.md) has a Docker command and the OpenAPI schema.

```
curl -H "Authorization: Bearer $LUMEN_KEY" -H "Content-Type: application/json" \
  -d '{"format":"lumen-verify/0.1","answer":"The cache is flushed when the server stops.","passages":["The cache is flushed when the server stops."]}' \
  http://127.0.0.1:7700/v1/verify
```

- It needs an API key even on localhost, unless the server starts with `LUMEN_VERIFY_OPEN=1`. Creating a key turns authentication on for every `/v1` route and `/mcp`.
- The verifier is the active pipeline's `verify.model`, and it is never replaced by another model. If it is not downloaded or does not load, the answer is `503 verify/model-unavailable` naming `lumen pull <id>`. Nothing is downloaded.
- This route keeps its inputs. The question, the answer, the passages and one [claim row](configuration.md#claim-capture) per checked sentence are stored in the local database as a trace of kind `verify`, readable only by the owner and keys in group `*`. Nothing is sent anywhere. Unreviewed rows are deleted after `learning.retention_days` (90), and `learning.capture_verify = false` stores nothing.
- Limits: 64 passages, 200 sentences and 1 MB per request (`LUMEN_VERIFY_MAX_PASSAGES`, `LUMEN_VERIFY_MAX_SENTENCES`, `LUMEN_VERIFY_MAX_BYTES`, the last capped at the 8 MB body limit). Over a limit is `413 verify/too-large`; a malformed request is `400 verify/invalid-request`.
- With `options.assurance: "exact"` no model runs, so `verify/model-unavailable` cannot happen; the check still takes one of the two slots.
- With `options.assurance: "high"` the sentences inside the `verify.cascade` band are judged again by the cascade backend, loaded once on first need. It answers `503 verify/backend-unavailable` when that backend is not downloaded and `503 verify/does-not-fit` when it needs more free memory than there is; it never falls back to the first verdict. Without a cascade in the pipeline, `high` is `400 verify/invalid-request`.
- A verifier that fails on a sentence, or returns a score that is not a number, fails the whole request with `503 verify/backend-failed`. A failed check is never reported as `unsupported`, and no other checker takes its place.
- A streamed answer whose checker does not load or fails ends with an `error` event and a `done` status of `failed`, and the stored trace says so. The lexical checker runs only when `verify.model` is `lexical`. A repair candidate whose check fails is rejected as `checker_failed` and never replaces the sentence.
- At most two checks run at once. A third gets `503 verify/busy` with `Retry-After: 1` straight away.
- Under `lumen serve --certificate <file>` every report carries a `certificate` field and `verified_text` holds only sentences at or above the certified threshold. A request for another assurance preset is `409 verify/certificate-stale`. A certificate that does not match the running configuration stops the server from starting (exit 5).
- Under `--monitor <monitor.json>` the `certificate` field carries `monitor`: `state` (`unmonitored`, `healthy` or `alarm`), `labels`, `e_value`, and in alarm the `action` taken and a `notice`. With `--on-alarm abstain` (the default) an alarmed server returns no `verified_text`; `exact` returns only verbatim quotes with `released: false`; `annotate` releases as usual. `monitor.json` is reloaded when it changes, and a file that no longer loads fails the request closed.
- `/metrics` exports `lumen_monitor_state` (0 unmonitored, 1 healthy, 2 alarm) whenever a certificate is enforced, and with a monitor also `lumen_monitor_labels`, `lumen_monitor_flagged`, `lumen_monitor_e_value`, `lumen_monitor_alarm_e_value`, `lumen_monitor_null_mean`, `lumen_monitor_window` and `lumen_monitor_label_rate`.

## Asking a question

```
curl -N http://127.0.0.1:7700/v1/query \
  -H 'content-type: application/json' \
  -d '{"collection": "docs", "query": "how are backups verified?"}'
```

The request also takes `k`, `budget_tokens`, `rerank`, `pipeline`, `index_id`, `provider` and `verify`. Events arrive in this order:

| Event | Payload |
| --- | --- |
| `retrieval` | `trace_id`, ranked `hits`, numbered `sources` with document spans, retrieval `signals`, stage timings |
| `token` | answer text as it is generated |
| `citation` | the index of a finished sentence and the source tags it cites; the sentence text is in its `claim_check` |
| `claim_check` | the verifier's verdict for that sentence: `supported`, `partial` or `unsupported` |
| `abstain` | `reason` (`no_evidence`, `weak_retrieval`, `unmentioned_term`, `unsupported_answer`, `off_topic`, `missing_slot`), confidence and a message |
| `model_failed` | `message` says what happened. `next` is the next model the policy allows (`provider`, `name`, `model`, `local`), and is left out when there is none. It is not asked: send the question again with its `provider` to use it |
| `done` | `status` (`verified`, `provisional`, `abstained` or `failed`), the full draft `answer`, `verified_answer` (only the supported sentences, in strict mode), whether it abstained, confidence, verifier coverage, generator name, timings, and `error` when it failed |
| `error` | a message |

### Asking in a project or a conversation

Four optional fields change how a question is answered. Without all four, `/v1/query` works as described above.

| Field | Meaning |
| --- | --- |
| `conversation_id` | the question and the answer are written into this conversation, and its earlier messages are sent to the model |
| `project_id` | the question is answered with the goal, the instructions and the collections of this project; a conversation brings its own project |
| `parent_id` | the message of this conversation that the question follows; the default is the newest one. An earlier message starts a new branch, and the model receives only the messages that lead to it. The id of a question with the same text gives that question one more answer and does not store it twice. An empty string starts the conversation anew. Needs `conversation_id` |
| `mode` | `auto` (the default when one of the others is given), `sources` or `chat` |

A question in an archived project is answered with `409`. Asking in a conversation writes to it, so the key needs the `editor` role.

- `sources` searches and gives a checked answer or says that nothing was found, as a request without these fields does.
- `chat` does not search. The answer comes from the model alone.
- `auto` searches when the project has indexed collections. Good evidence leads to an answer from the sources. A project without sources, or a question that has nothing to do with them, leads to `chat`. A question that is about the sources but has no answer in them is `not_found`.

`collection` stays a required field. Send an empty string to search all collections of the project; a name limits the search to that one. When a project has several collections, each is searched and the answer comes from the one with the best evidence, not from a mix. With `index_id`, only the collection that owns the index is searched, and an index of no collection in the project is answered with `404`.

When the search of one collection fails, the others are still searched and `unsearched` names the one that failed. If they hold no answer, the basis is `incomplete` and not `not_found`, because the answer may be in the collection that was not searched. If every search fails, the question fails.

Three more events are sent:

| Event | Payload |
| --- | --- |
| `started` | `mode`, `project_id`, `conversation_id`, and the ids of the stored question (`question_id`) and answer (`message_id`) |
| `context` | how many earlier `messages` the model receives, how many were `withheld` because this model may not read them, the `summary` of older messages, and which of `instructions` and `goal` were `shortened` |
| `sections` | `basis` (`checked`, `mixed`, `model`, `not_found` or `incomplete`), the `sections` of the answer, each with a `label` (`checked` or `unchecked`), a `title` and a `text`, `provenance`, where the used files come from, and `unsearched`, the names of collections whose search failed |

`provenance` is sent for `checked` and `mixed` answers. `origins` gives the date of each file and whether it is from the user (`mine`) or from `others`. The date is the one written in the file or set for it (`dated`), else its last change (`changed`), else the day it was added (`added`). `disagreements` names two files that say different things about the answer, both with their date and sentence. `only_from_others` lists the checked sentences that no file of the user supports. These marks inform the reader and give no rights.

**Show `sections`, not the `answer` of `done`.** The server decides the label of every sentence. In `auto`, a sentence is `checked` only when the verifier supports it, and the server writes its source tag from the evidence the verifier found. Every other sentence is in the section titled "From the model, not checked", without a tag. A sentence that contradicts the sources is left out. Labels such as "Checked:" that the model writes itself are removed. The `answer` in `done` is the raw text of the model.

The history sent to the model has a fixed size: up to 6,000 characters of project instructions, 1,000 of the goal, 6,000 of the last messages (12 at most) and 1,200 of a summary. The summary lists the first sentence of older messages and is made without a model. It is stored with the answer that used it. The messages themselves are never shortened or deleted. The model receives the goal, the messages and the summary as data, and they never count as evidence.

An answer is stored while it is written. Closing the request stops it: the message gets the status `stopped` and keeps its text. A provider error gives `failed`, also with the text so far. When Lumen itself is killed, the message becomes `stopped` when its lease ends, after about a minute.

### Connections

```
curl http://127.0.0.1:7700/v1/connections \
  -H 'content-type: application/json' \
  -d '{"provider": "local", "base_url": "http://127.0.0.1:1234/v1", "model": "my-model"}'
```

`provider` is a name from `configs/providers.yaml`, which then gives the address and the model, or a new name together with `base_url` and `model`. `label` is optional. An online provider also needs `key`. The key is kept in the keychain of the computer and no route returns it; `notice` says when it could only be kept in memory.

The model is tested before the answer comes back. `status` is `working` or `failed`, `capabilities` holds what the test found, and `problem` says in one sentence what went wrong. `POST /v1/connections/{id}/test` tests it again. When a working connection is only out of reach, too slow, rate limited or in trouble for the moment, it stays `working` and `problem` says so.

`PATCH` changes `label`, `model` or `key`. A new model or key is tested first and saved only when it can answer. Otherwise the request is refused with `400`, the reason is in `detail`, and the connection keeps its old key and model. The answer is `409` when another request changed the connection during the test. To change the address, add a new connection. An answer that is running when its connection is changed or removed is finished with the old one.

A connection is refused with `400` when its address is inside a private network or an online address does not start with `https://`, and with `403` when somebody other than the owner connects a server on this computer. Text that looks like a key is refused with `400` in every field but `key`.

### Tool servers

A tool server is a program on this computer (`"route": "program"` with `command`), or a server at an address on the internet (`public_web`) or on this computer (`local_web`), both with `url`. A program is not kept in a sandbox: it can do what your account can do. The agent does not use these servers yet.

```
curl http://127.0.0.1:7700/v1/tool-servers \
  -H 'content-type: application/json' \
  -d '{"name": "notes", "route": "local_web", "url": "http://127.0.0.1:9000/mcp"}'
```

A web server can have a `key`, a program can have `variables`, which are its only secrets. `PUT …/key` replaces them, and an empty body removes them. No route returns them. A new server is off and in no project; `PATCH` with `{"enabled": true}` turns it on.

`POST …/look` starts or asks the server once and lists its tools. `standing` is `new`, `changed` or `approved`, and `dropped` names the tools that were left out and why. `PUT …/tools/{tool}` with the `digest` from that list approves this exact definition. `class` can be `read_outside`, `undoable` or `irreversible`; without it the tool counts as irreversible. Any change by the maker asks again.

When `sign_in_needed` is true, `POST …/sign-in` with `{}` answers with the `host` that will ask for the sign-in, the `rights` it will be asked for, and the `page` to open in the browser. Without a `page` that host does not register programs by itself: send `client_id`, and `client_secret` if you got one there. `GET …/sign-in` tells whether it is `waiting`, `done` or `failed`. A sign-in waits for 10 minutes, and a new one takes the place of an open one.

### Spending limits

A call is written down with an upper bound, the estimated input plus `max_tokens`, before it is sent. When the model reports its counts, they replace the bound. A call that was stopped, failed or sent no counts keeps an estimate, and `estimated_usd` and `calls_without_tokens` say how much of a sum that is. A request the server refused with a 4xx status costs nothing. Tokens a provider writes to its cache are priced at twice the input price, the highest rate for a cache write, so such a sum may be higher than the bill.

A `stop` limit refuses the next call when the recorded sum, open calls included, has reached it, so at most one call passes it. The answer is then `extractive (spending_limit)`. A limit belongs to a connection. Requests through `lumen proxy` are counted but have no connection, so no limit stops them.

### No model connected

When no provider has its key and no local server accepts a connection within one second, `/v1/query` and `/v1/chat/completions` answer `503` with an `application/problem+json` body before any search, and the MCP `ask_knowledge` tool and `lumen ask` report the same error:

```json
{"type": "/problems/no-model-connected", "title": "Service Unavailable", "status": 503, "detail": "no model connected: add a provider API key to .env or start a local model server, then try again"}
```

A provider name that is in no list, whether from the request or the pipeline, answers `400` and names it.

Match on `type`. A `no_llm` collection and `LUMEN_NO_LLM` never get it: their answers are extractive by choice.

## OpenAI-compatible endpoint

`/v1/chat/completions` accepts the OpenAI chat format, streaming or not. The `model` names the collection as `lumen/<collection>`; `GET /v1/models` lists them. The last user message is the question. The answer text carries the `[S1]` citation tags, so any OpenAI client works unchanged. Both forms return only the final text: the verified answer, the abstain message, or a provisional answer that starts with "Unverified draft: unsupported sentences are not removed." A streaming call sends that text in one chunk once checking is done, so it never carries a sentence the verifier rejects. A failed answer is an error, and a failed stream ends without `[DONE]`. The native `/v1/query` stream is the one that sends draft tokens as they are generated, followed by `done` with its `status`.

```
curl http://127.0.0.1:7700/v1/chat/completions \
  -H 'content-type: application/json' \
  -d '{"model": "lumen/docs", "messages": [{"role": "user", "content": "how are backups verified?"}]}'
```

## MCP

Lumen is an MCP server (protocol `2025-06-18`) over streamable HTTP at `/mcp` and over stdio with `lumen mcp`. It lets a coding agent or chat client search and index team knowledge without opening the web app. Six tools are read-only; `index_source` is the one write tool.

| Tool | Input | Returns |
| --- | --- | --- |
| `list_collections` | none | each collection with its document count and whether it is indexed |
| `search_knowledge` | `query`, `collection`, `k` (1–20, default 5) | passages with document id, character span and confidence; no LLM needed |
| `ask_knowledge` | `question`, `collection` | a cited answer with per-sentence checks, or "not found" when the evidence is weak |
| `check_answer` | `trace_id` of an earlier answer | for each sentence whether it [still holds](#is-an-old-answer-still-true), with the text of its sources then and now; no LLM needed |
| `get_source` | `document_id`, `start`, `end`, `revision`, `context` (default 400 characters each side) | the passage around a cited span |
| `index_source` | `collection`, `source` (absolute folder or file path, or git URL) or `urls`, `wait_seconds` (default 0) | the job id at once, or the ingest report when indexing finishes within `wait_seconds`; an indexed collection is refreshed with the pipeline of the index that search reads |
| `job_status` | `job_id`, `wait_seconds` (default 0) | progress of an indexing job |

`collection` may be left out when a `docs` collection exists or only one collection exists. `index_source` creates the collection if needed and is safe to repeat: unchanged documents are skipped. Errors say what to do next, for example by listing the collections that exist.

HTTP is the recommended setup: one `lumen serve` process keeps the models loaded and serves every client. Claude Code:

```
claude mcp add --transport http lumen http://127.0.0.1:7700/mcp
```

With API keys on, add `--header "Authorization: Bearer <key>"`. Clients that start servers themselves can use stdio, which does not go through the HTTP guard:

```json
{ "mcpServers": { "lumen": { "command": "lumen", "args": ["mcp"] } } }
```

A typical agent session: `list_collections`, then `index_source` with `{"collection": "runbooks", "source": "/srv/wiki/runbooks"}`, then `search_knowledge` or `ask_knowledge` against `runbooks`.
