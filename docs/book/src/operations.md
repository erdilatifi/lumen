# Running and scaling

## One process

`lumen serve` is the whole server: API, MCP endpoint, web app, background ingest jobs and the models. Everything it keeps is under the data directory:

| Path | What |
| --- | --- |
| `lumen.db` | SQLite in WAL mode: conversations, connections to model providers (never their keys), collections, documents and their revisions, chunks, the embedding cache, traces, test sets, experiments, keys |
| `indexes/<id>/vectors/vectors.f32` | the vectors of one index, read into memory as int8 codes at start-up |
| `indexes/<id>/keyword/` | the tantivy keyword index of one index |
| `tools/` | one working folder for each program that was added as a tool server. What the program writes there is its own, and it is removed with the server. `lumen backup` copies it, the daily backup does not |
| `backups/` | copies of `lumen.db` made before an upgrade, see below |
| `owners/` | one empty locked file for each running Lumen process, so that no other process takes over its work while it runs. Keep the data directory on a local disk: the database and these locks are not reliable on a network share |

### Upgrades of the database

A new version of Lumen may change the layout of `lumen.db`. This happens when a command opens the database for the first time after the update. Before the change, Lumen writes a full copy to `backups/before-<version>-<time>.db` in the data directory, where `<version>` is the program that makes the change and `<time>` is in UTC, and checks the copy with SQLite `PRAGMA quick_check`. Only then the change starts, in one transaction: if the process is stopped at any point, the old database is still there and the next start tries again.

- The last 3 copies are kept; older ones are deleted after a successful upgrade. Other files in the folder are not touched.
- The copy needs free space of about 1.1 times the database plus 64 MB. With less, Lumen stops with a message and changes nothing.
- A big database takes longer to open this one time. The log shows when the copy starts and its size, how many percent are written, at most one line every 2 seconds, when the copy is being checked, and when the upgrade starts. The check has no percentage. The server answers only after the upgrade. Other Lumen processes that open the same database wait for it and say so in their log after about 5 seconds.
- A new, empty database makes no copy. Search indexes are not copied, because they can be built again from the database.
- A database that was last used by a newer Lumen is refused with a message and is not changed.

To go back to the older version: stop Lumen, move `lumen.db`, `lumen.db-wal` and `lumen.db-shm` out of the data directory, copy the file from `backups/` to `lumen.db`, and start the older version. Everything added after the upgrade is missing from that copy.

### Backup

Back it up with `lumen backup <folder>`. The folder must be empty or missing and outside the data directory. The database is copied with SQLite `VACUUM INTO`, which is consistent while the server runs; the index files and calibration files are copied as they are and the `backups/` and `owners/` folders are left out, so take the backup while no ingest job runs, or stop the server first. This backup holds the secrets in the data directory, such as `share.key` and `proxy.token`, so keep it as safe as the data directory itself; the daily backup does not hold them. `lumen restore <folder>` copies a backup into an empty data directory and refuses one that already holds `lumen.db`. Models are re-downloaded when missing, so `LUMEN_MODELS_DIR` needs no backup.

### Daily backup

It is off until `LUMEN_BACKUP_DIR` names a folder outside the data directory. `lumen serve` then saves one backup for each day (UTC) as `lumen-<year>-<month>-<day>` in that folder. It looks at the start and then every 10 minutes. While an index is being written it waits and tries again. A failed copy is logged and removed, so a folder with a dated name is a complete backup. Each backup carries a `lumen-daily-backup` file naming its data directory. The newest 7 are kept, and only folders with that file for this data directory are ever deleted. A folder in the place of today's backup that the daily backup did not make is left as it is and a warning is logged. Use one folder for each data directory.

The daily backup holds the database, `indexes/`, `calibration.json` and `calibrations.json`, and nothing else from the data directory. So it holds no key: `share.key` and `proxy.token` are left out, and provider keys are read from the environment, so set them again on the other machine. A new signing key is made at the next share, and `lumen share verify` then reports older packages as not signed by this deployment. API keys are in the database as hashes only and keep working. With Qdrant the vectors are not in the data directory and are not in the backup. Restore it with `lumen restore <folder>/lumen-<year>-<month>-<day>`.

### Export everything and restore in the web app

Settings has a card called "Backup and restore". Both actions need the owner or an admin key in group `*`.

"Export everything" saves `lumen-export-<date>T<time>` into a folder you name, given as a full path outside the data directory. It holds what a daily backup holds, so no key, and it is never pruned. While an index is being written it is refused.

"Restore" takes the full path of a backup folder. Lumen copies the database, indexes and calibration files into the data directory, checks the copy of the database, and changes nothing else yet. A folder that fails the check is refused, and so is a data folder that a running Lumen has open. The next `lumen serve` swaps the copy in and moves the earlier data to `before-restore-<date>T<time>` in the data directory. If the swap fails, the earlier data is moved back and the server starts with it. If it cannot be moved back, the server does not start and names the folder that holds it. While another Lumen process is using the data directory, nothing is swapped and the restore keeps waiting. A process that opens the data in the short moment between that check and the swap is not noticed, so start other Lumen processes only after the restore; both copies are kept. The card shows why the last try failed. Keys on this computer stay as they are. The kept folders are not deleted by Lumen and are not part of later backups; delete them when you no longer need them.

The server stops on Ctrl-C or SIGTERM. It stops taking new connections and lets running requests finish, including answers that are still streaming.

## Health and metrics

| Route | Answers |
| --- | --- |
| `GET /health` | `ok` while the process runs |
| `GET /ready` | the number of collections, once the database answers |
| `GET /metrics` | Prometheus text format |

| Metric | Meaning |
| --- | --- |
| `lumen_stage_duration_ms{stage}` | histogram per stage: `embed`, `dense`, `keyword`, `fusion`, `rerank`, `retrieve_total`, `first_token`, `answer_total`, and `http/v1/<route>` for each API route |
| `lumen_http_requests_total{route,status}` | requests by route and status code |
| `lumen_rate_limited_total` | requests answered 429 |
| `lumen_requests_in_flight` | requests being served |
| `lumen_generation_cache_hits_total`, `_misses_total` | cached LLM answers, keyed by model, prompt and context |
| `lumen_llm_breaker_open{provider}` | 1 while a provider's circuit breaker is open |
| `lumen_embed_batches_total`, `_items_total`, `_queue_depth{embedder}` | embedding micro-batching and its backlog |
| `lumen_uptime_seconds` | time since start |

## Docker

`deploy/docker-compose.yml` builds one image with the binary, the web app and `configs/`. The container runs as an unprivileged user, keeps data and models in two volumes, publishes port 7700 on loopback only and is capped at 2 GB of memory.

```
docker compose -f deploy/docker-compose.yml up --build
docker compose -f deploy/docker-compose.yml exec lumen lumen ingest /corpora/rust-book --collection rust
```

`data/corpora` is mounted read-only at `/corpora`, and a `.env` in the repository root is passed in. Compose parses that file itself and stops at a line ending in `;` (`KEY="value";`), which `lumen` accepts; write `KEY=value` or `KEY="value"`. Two profiles add services:

| Profile | Adds | Use it with |
| --- | --- | --- |
| `stack` | Qdrant 1.15 | `LUMEN_VECTOR_BACKEND=qdrant QDRANT_URL=http://qdrant:6333` |
| `observability` | Prometheus, scraping `/metrics` every 15 s, on port 9090 | nothing else |

```
LUMEN_VECTOR_BACKEND=qdrant QDRANT_URL=http://qdrant:6333 \
  docker compose -f deploy/docker-compose.yml --profile stack --profile observability up --build
```

Every release builds the image from these files, starts it with the default `LUMEN_HOST` and checks `/health` through the published port before pushing it.

Inside the container the server listens on all interfaces. Requests through the published loopback port carry a loopback `Host`, so the keyless mode still works from the same machine. To publish the port beyond loopback, create a key first ([Security model](security.md)).

## Scaling out

One process with SQLite and exact vector search was measured up to one million chunks on a 5.8 GB laptop:

| Chunks | On disk | Server memory | Retrieval p50 | Retrieval p95 |
| --- | --- | --- | --- | --- |
| 126,000 | 1.1 GB | 78 MB | 45 ms | 65 ms |
| 378,000 | 3.2 GB | 165 MB | 80 ms | 108 ms |
| 999,600 | 8.5 GB | 428 MB | 135 ms | 163 ms |

The run used a hashing embedder with the same 384 dimensions as the default, so storage and search costs carry over, while ingest speed does not: on a CPU, the default embedder is the slow part of any large ingest. Dense search grows linearly, by about 0.1 s per million chunks. The method, the ingest numbers and the extrapolation are in `docs/scaling.md`.

Large ingests are built to survive: folders are read one file at a time, chunks are written in batches, the keyword index is committed every 50,000 chunks, and running the same ingest again skips the documents already indexed. The Observatory projects a sample of at most 20,000 points.

Past a few million chunks, this is how it would grow. Only the first move in the first row is built.

| Pressure | First move | Next move |
| --- | --- | --- |
| More chunks than exact search can scan | `LUMEN_VECTOR_BACKEND=qdrant`, with HNSW and scalar quantisation; it passes the same conformance tests as the exact index | A Qdrant cluster, sharded by collection |
| More concurrent questions | Stateless `lumen serve` replicas behind a load balancer, with rate limits moved from memory to Redis | Separate retrieval and answer services, so retrieval scales on CPU and answers on LLM quota |
| Metadata writes | SQLite in WAL mode handles one writer; move the store to Postgres with the same schema | Read replicas for traces and experiments |
| Embedding and rerank cost | Micro-batching is in place; add an inference server with a GPU | Share the query-embedding cache between replicas |
| Large ingests | Ingest jobs already run in the background; put them on a queue | Workers per source type |
| An Observatory with a million points | The projection samples 20,000 points; tile it on the server by level of detail | Train a small network to stand in for UMAP so a new vector projects in under a millisecond |

Spans, the trace format, the eval harness and the quality gate stay the same in every row: none of them depends on where the vectors live. The load-test numbers behind the current limits are in `docs/devlog/M6.md`: retrieval holds p95 under 100 ms at 100 concurrent users, and a full checked answer runs at about 7 per second on a 4-core runner, bound by the reranker and the verifier on CPU.
