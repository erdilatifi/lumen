# Troubleshooting

Every error Lumen reports names its cause, the setting or input involved, and either a command or a link to one of the sections below. Each case is covered by a test in `crates/lumen-server/tests/failure_matrix.rs`, `crates/lumen-server/tests/proxy_certificate.rs` or `crates/lumen-cli/tests/failure_matrix.rs`, or by the test its section names.

## Missing model

A verifier or embedder is named but its files are not in the models folder (`LUMEN_MODELS_DIR`, default `~/.cache/lumen/models`). `lumen verify` exits with code 3 and the HTTP API answers `503 verify/model-unavailable`. Nothing is downloaded on its own.

```
lumen pull nli-deberta-v3-xsmall
```

`lumen doctor` lists which models are present. `--assurance exact` keeps only verbatim quotes and loads no model.

## Damaged model file

A model file in the models folder is broken: the model does not load, and the message names `lumen pull <id>`. `lumen pull <id>` checks every file that is already there against its pinned SHA-256, downloads a wrong one again, replaces it only after the new bytes are checked, and says which file it replaced. A normal start does not hash the files. Covered by the tests in `crates/lumen-models/src/download.rs`.

## Damaged search index

Search stops with `the search index of collection '<name>'`, followed by what is wrong: a file of the index cannot be read, the index is empty although the database holds chunks for it, or vector entries are lost: the vector file holds fewer entries than were written to it, or bytes of an entry were changed. For lost vector entries, index the collection's sources again; this repairs the index while Lumen runs, also for a document whose source is gone, because Lumen still holds its text. Otherwise, or if that fails, stop Lumen, delete the folder the message names, start Lumen again and index the collection's sources again. Your documents are kept, and cached embeddings are used again. Indexing again also writes any document whose vector entries are missing, for example after only the vector folder or the Qdrant collection was removed. Lumen never deletes an index by itself. Covered by `crates/lumen-server/tests/bad_days.rs`. These checks do not cover every kind of damage. Each vector entry has a checksum in `vectors.sums`. A change to the index is first written to `vectors.redo` and finished the next time the index is used if Lumen stopped in the middle of it, so an interrupted change is not reported as lost entries. This covers Lumen or its process stopping, not a power cut: the files are not forced to disk. An index written by an earlier version has no checksums until this version opens it, so bytes changed before then are not detected.

## No network

`lumen pull` could not download a file from Hugging Face. The message names the URL, the cause and the number of attempts. A timeout, a broken connection or a busy server is tried up to four times, and a cut download goes on where it stopped. The finished file is always checked against its pinned sha256. An answer such as `404` or `403` is not tried again.

- Behind a proxy, set `HTTPS_PROXY` (and `HTTP_PROXY`) and run `lumen pull` again.
- A timeout with no proxy is often short-lived: run `lumen pull` again after a few minutes.
- On a machine with no network, download the same files on another machine, or copy its models folder, and place them at the path the message names, under `LUMEN_MODELS_DIR`. `lumen doctor` then shows whether Lumen finds them.

## Upstream unreachable

The proxy could not reach the LLM server it forwards to, or the server did not answer in time. The proxy answers `502 proxy/upstream-error` or `504 proxy/upstream-timeout`.

- Check the `--upstream` URL: it includes the `/v1` prefix, for example `http://127.0.0.1:11434/v1`.
- Check that the server is running and answers `curl <upstream>/models`.
- A slow server needs a larger `--timeout`.

## Bad input

The input could not be read or parsed. The message names the file and, for JSON Lines, the line number.

- `lumen verify` reads one JSON object per line, each with `answer` and `passages`; see [Command line](cli.md). Check the named line with a JSON validator. `-` reads stdin.
- A missing file or folder is named as given; paths are relative to the current folder. `lumen ingest` on a missing path creates no collection.
- `lumen ask` and `lumen query` need a collection that exists. Index it first with `lumen ingest <path> --collection <name>`, and list what exists with `lumen collection list`.

## Unknown model

A model id in the pipeline's `verify.model`, the proxy's `--backend` or `lumen pull` is not in the registry. The message lists the known ids; [Models and licences](models.md) describes each one. `lexical` needs no download. A custom backend lives under `<models dir>/backends/<id>`.

## Stream cut

A streamed answer ended early: the upstream closed the stream before `[DONE]` without a finish reason (`x-lumen-reason` and the final `lumen` chunk say `upstream_cut`), or it sent an error or unreadable event (`upstream_error`). The proxy never judges a partial answer: it is marked `unverified` with a warning naming the cause. Check the upstream logs, then retry the request.

## Full disk

`the disk is full: free some space on it and try again` means a disk Lumen writes to has no room left: the data folder, the models folder or the folder of a backup. The end of the message names the file or the cause. What was stored before is kept. Free some space, then index, ask, back up or download again.

## Memory pressure

The proxy bounds memory with limits rather than failing under load.

- `--max-response-bytes` caps how much of an upstream reply is held. A larger reply ends as `unverified` with reason `upstream_too_large` when streamed, or `502 proxy/upstream-too-large` otherwise. Raise the limit if the replies are expected to be that long.
- `--permits` sets how many replies are checked at once and `--queue` how many more may wait. When both are full the proxy answers `503 proxy/busy` with `Retry-After: 1`. Retry after that many seconds, or raise the two flags if the machine has memory to spare.

## Wrong token

The proxy needs `Authorization: Bearer <token>`. The token comes from `LUMEN_PROXY_TOKEN`, or else from `<data>/proxy.token`; `lumen proxy token` prints it. Clients that use the OpenAI SDK pass it as the API key.

`lumen serve` with API keys needs `Authorization: Bearer <key>` with a key from `lumen key create <name>`. `lumen key list` shows which keys exist; a revoked key stays refused.

## Alias change

The upstream answered with a model other than the one the proxy expects: either the `--model` pin or the generator named in the certificate. An alias such as `latest` can move to a new model without notice. The release is marked provisional, or refused with `502 proxy/model-mismatch` when `--on-model-mismatch block` is set.

- Pin the upstream deployment with `--model <exact id>` so the alias cannot move under you.
- If the new model is intended, issue a new certificate for it.

## Git source refused

`lumen ingest` answers `git source '<path>' must be an https://, ssh:// or git@ URL`. Only remote repositories are cloned; a local or `file://` repository is refused so that its configuration and hooks never run. Ingest the working folder of a local checkout instead (`lumen ingest ./repo -c code`). Covered by `git_sources_must_be_remote_urls` in `crates/lumen-ingest/src/load.rs`.

## Web app asks for an API key

Once a key exists, every API call needs one, and the web app shows "This server needs an API key" above every screen. Paste a key from `lumen key create <name>`; it is kept in that browser's local storage only. "The server refused the API key saved in this browser" means the key was revoked or belongs to another data directory: paste another one, or replace it in **Settings** → API keys. `lumen-lab` reads its key from `LUMEN_KEY`. Covered by `web/src/components/key-prompt.test.tsx` and `test_sends_the_key_from_lumen_key` in `python/tests/test_client.py`.

## Help, status and crash files

Open **Settings**, then **Help and status**. The page shows the version and channel, the data folder, how much space each part takes, and the checks of `lumen doctor` in plain words. Only the owner of the server, or an admin key for every group, can open it.

When the program stops on an internal error, it writes a short file to the `crashes` folder inside the data folder. The desktop app also writes one when its server stops by itself. A file holds the program, its version, the system and the place in the code, or how the server ended. It holds no error message, document text, question or key. Lumen keeps the newest 20 and sends none of them: read them on the page, save a copy, and attach it to your report yourself.
