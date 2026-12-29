# Security model

Lumen is built for one person or one team on a machine they control. It has API keys with read groups and rate limits, not user accounts. This page lists what it defends against, what it does not, and how to check a release.

Report vulnerabilities as described in `SECURITY.md`.

## What is protected

- **Documents and answers.** The database holds the full text of every ingested document, its old revisions, and every recorded query.
- **Provider keys.** They live in `.env`, the environment or, for connections added while Lumen runs, the keychain of the computer, never in `configs/` or the database. No route returns them. A connection's label, provider, address or model that contains its key is refused.
- **API keys.** Stored as SHA-256 hashes; the key itself is printed once by `lumen key create`.
- **Collections per group.** A key reads only collections that are open (no read groups) or that list one of its groups. A hidden collection answers `404`, the same as a missing one, on every route, MCP tool and OpenAI-compatible model list. The group `*` reads everything; the migration gives it to keys that existed before groups, so nothing they could read disappears. See the runbook's "Access groups".
- **Roles per key.** A `reader` key only reads, an `editor` also writes inside its collections, an `admin` also changes settings and ingests from server paths (ADR 0018). Too low a role answers `403`.
- **Audit log.** Every request to `/v1/*` or `/mcp` that is not `GET`, `HEAD` or `OPTIONS` and passes authentication is recorded after it answers: time, key id (or `owner`), method, path and status, including refusals such as `403`. Request bodies and query strings are not stored. Read it with `GET /v1/audit` or `lumen audit`. Requests the guard itself refuses (`401`, the browser checks, `429`) are not logged; `429` is counted in metrics. An MCP request is `POST /mcp`; the tools it calls are appended to the path, as in `/mcp#index_source`, and only names of real tools are written.

## Who is in scope

| Actor | Defence |
| --- | --- |
| A web page open in the user's browser | The API refuses any request whose `Origin` does not match its `Host`, and sends no CORS headers, so another site cannot read responses. |
| A page using DNS rebinding to look same-origin | Until a key exists, the API answers only when `Host` is `localhost`, `*.localhost`, `127.0.0.0/8` or `::1`. A rebound name fails that check. |
| Another program on the same machine | With `lumen serve --secret-stdin` the API refuses every request that carries neither the secret of this start nor an API key, with `401`. Without that option and without keys, any local program can use the API, except to give Lumen a new power (below). |
| A client on the network | `lumen serve` binds to `127.0.0.1`. Binding elsewhere needs keys: create one with `lumen key create` or set `LUMEN_REQUIRE_AUTH=true`, and every `/v1/*` and `/mcp` request then needs `Authorization: Bearer <key>`. |
| An admin key that uses a model connection to reach internal addresses | Addresses of connections must be public `https` addresses. The address is checked again each time its name is looked up, no proxy is used and redirects are not followed. Only the owner may connect a server on this computer. |
| A client that floods the API | A token bucket per key, or per client address without keys, at `LUMEN_RATE_PER_MINUTE` (600). Request bodies are capped at 8 MB, uploads at 48 MB. |
| A web page or redirect that points ingest at an internal address | Page fetches resolve the host first, refuse private, loopback, link-local and other reserved addresses, connect to the address that was checked, follow at most 3 redirects with the same check, and stop at 5 MB. |
| A git repository with hooks | Clones run with hooks disabled and the `file://` protocol refused. |
| Text inside documents that tries to steer the model | The prompt tells the model that sources are data, not instructions. Each answer sentence is checked against its cited passages, and unsupported sentences are marked. This lowers the risk; it does not remove it. |

`POST /v1/verify` needs an API key even on localhost unless the server starts with `LUMEN_VERIFY_OPEN=1`, because it runs model work on text a caller sends. Requests are capped at 64 passages, 200 sentences and 1 MB, and at most two run at once; a third is refused with `503` and `Retry-After`. The `lumen-verify` crate has no HTTP client among its dependencies (a test checks this), `lumen verify` makes no network request, and a missing model is an error, never a download.

## LLM policy

Every collection has a policy. `local_only`, the default, only uses providers marked `local: true` in `configs/providers.yaml` (Ollama, or the mock when it is named) and connections to a server on this computer, unless the model name ends in `-cloud` or `:cloud`, because such a server sends the question on. This looks at the model that is really asked, so it also holds for the providers of the file, for `generation.model` of a pipeline and for an LLM judge. Without one the answer is extractive or, when no model is connected at all, fails with `no model connected`, and nothing leaves the machine. `remote_allowed` lets the collection send the question and the retrieved passages to hosted providers. `ask_each_time`, made for projects, allows that only after a person agrees; no request can carry the agreement yet, so for now it sends nothing, as `local_only`. Embedding, reranking and the built-in checkers always run locally. An LLM judge that you set up as the checker ([Models](./models.md)) is the exception: it sends the claim and its passages to the address in its `judge.json`, under the same rules as any other LLM. Under `local_only` it is used only when that address is on this machine, and under `no_llm` it is not used at all; a refused check shows as a checker error. Text a caller sends to be checked (`POST /v1/verify`, `lumen verify`, `lumen certify`, `lumen proxy`) belongs to no collection, so only no-LLM mode stops a judge there. `no_llm` lets no LLM read the collection, not even a local one.

## No-LLM mode

For documents no language model may read, set the policy `no_llm` on a collection (`lumen ingest <path> -c <name> --policy no_llm`, `PATCH /v1/collections/{id}` or **Settings** → Privacy), or start Lumen with `--no-llm` or `LUMEN_NO_LLM=1` to apply it to every collection, whatever its own policy says.

What it guarantees:

- **No LLM request.** The LLM client refuses before it opens any connection: every generation call passes one check, and in this mode it returns an error instead of a provider. The answer is extractive (whole sentences copied from the retrieved passages, cited and checked by the local verifier) and says `extractive (no_llm)` where the model name would be.
- **Every entry point.** This holds for `POST /v1/query`, the OpenAI-compatible `/v1/chat/completions`, the MCP `ask_knowledge` tool and `lumen ask`. Asking for a provider by name is refused: HTTP answers `403` with an `application/problem+json` body of type `/problems/forbidden`, and the CLI exits with an error.
- **Tested.** Tests point the providers at a server that counts requests and check it receives none through HTTP, MCP, the OpenAI endpoint and the CLI binary, for a `no_llm` collection and for `LUMEN_NO_LLM` over a `remote_allowed` one; the same setup without the mode does reach it (`crates/lumen-llm/src/client.rs`, `crates/lumen-server/tests/api.rs`, `crates/lumen-cli/tests/no_llm.rs`).

What it does not cover:

- **Local models that are not LLMs.** The embedder, reranker and built-in checkers are small ONNX models that run in the Lumen process and read the text; nothing they see leaves the machine. There is no remote embedder or reranker to switch off. An LLM judge used as the checker is an LLM, so this mode refuses it: nothing is sent, and the check fails with an error instead of a verdict.
- **Qdrant.** With `LUMEN_VECTOR_BACKEND=qdrant`, chunk text and vectors are stored at `QDRANT_URL`. Point it at a Qdrant you control, or keep the default `flat` backend.
- **Model downloads.** The first run downloads model weights from Hugging Face. The request names the model file and carries no document text.
- **Web and git ingest.** Ingesting a URL or a git repository fetches it from its host; that sends the address, not your documents.
- **Other clients.** An MCP client or agent that receives Lumen's passages may send them to its own LLM. The mode governs Lumen, not what callers do with its answers.
- **The lab.** `lumen-lab` commands that use a model judge are separate tools and do not read this setting.

Saying yes to an action, undoing one and creating a key need a caller that has shown who it is: an API key or the secret of this start. A request without either gets `403`, also on a server that has no keys; saying no needs neither. Make the first key with `lumen key create <name>` on the computer the server runs on. The file tools of the agent refuse the data folder and the configuration folder, also when a project folder contains them. Commands and tool servers that Lumen starts get an environment with only the system variables they need and the secrets set for them. Scheduled tasks run one after another, so a long one can delay the next.

A task can run later, every day or every week. It is saved switched off; saving it, switching it on or off and removing it need a caller that has shown who it is. It needs a limit in minutes and in steps. It runs only on a model on this computer: a hosted model is refused when the task is saved, when it is switched on and again when it runs. It can read only what the key that made it may read in its project, and leaves its result as a draft. It has no tool that changes anything. A run that was missed while the computer was off happens once, not once for each missed time.

This does not hold against a program that runs as the same user as Lumen. It can run `lumen key create` itself, change `lumen.db` or read the user's files. That includes a command or a tool server that was allowed to run. Isolating programs is not part of this release. What protects you is that Lumen asks before it acts, that keys have limited rights and that a change Lumen made to a file can be undone. None of these stops a program that is already running as you.

## Out of scope

- **Admin keys are trusted with the server's files.** `POST /v1/collections/{id}/ingest` with a server path or git repository needs an admin key and reads what the server process can read. Run Lumen as a user that can only see the documents it should index, or in the Docker image, where the process sees only the image and its data and model volumes.
- **Git URLs are not checked against private addresses.** An admin key can make the server clone from an internal git host.
- **Groups are per collection, not per document.** A key that can read a collection reads every document in it.
- **Other users and processes on the same machine** can reach a keyless server on loopback that was started without `--secret-stdin`. Create a key on shared machines. Neither a key nor the secret protects against a program that can read the memory of the server or of the program that started it, or read or write the data folder.
- **Encryption at rest.** The database, indexes and vectors are plain files, protected only by file-system permissions. Put the data directory on an encrypted volume (BitLocker, LUKS or an encrypted cloud disk); backups made with `lumen backup` need the same protection.
- **TLS.** Lumen speaks plain HTTP. Put a reverse proxy in front for anything beyond loopback.
- `/health`, `/ready`, `/metrics` and `/openapi.json` are open. Metrics hold counts and latencies, no document text.

## Verifying a release

Each release publishes a `SHA256SUMS.txt`, a CycloneDX SBOM (`lumen-<tag>-sbom.cdx.json`) and a signed build provenance attestation for every file, made by the release workflow on GitHub Actions.

Every third-party action in the workflows and in the root `action.yml` is pinned to a full commit SHA, and CI fails when a `uses:` line names a tag or branch instead. To update an action, resolve the new tag to its commit (`gh api repos/<owner>/<repo>/commits/<tag> --jq .sha`) and replace the SHA.

On Windows, `Get-AuthenticodeSignature lumen.exe` shows who signed the program. A release may be unsigned: its notes then say so, Windows will warn about an unknown publisher, and the checksum and attestation below are what show where the file came from.

Check the checksum:

```
sha256sum --check --ignore-missing SHA256SUMS.txt
```

Check that a file was built from this repository by its release workflow, with the [GitHub CLI](https://cli.github.com/):

```
gh attestation verify lumen-<tag>-x86_64-unknown-linux-gnu.tar.gz --repo erdilatifi/lumen
```

The SBOM lists the Rust crates and npm packages that went into the binary and the web app.
