# Runbook

Steps that need provider accounts, human judgement or long-running jobs. Commands run from the repository root unless a `cd` says otherwise. Build once first:

```
cargo build --release -p lumen-cli
cd python && uv sync --extra projection && cd ..
```

Start the server and the local mock LLM when a step needs them:

```
./target/release/lumen mock-llm --port 7701
LUMEN_LLM_PROVIDER=mock ./target/release/lumen serve --port 7700
```

### Hardware profile

At startup `lumen` reads the RAM, the physical and logical cores and the ONNX Runtime execution providers, and picks a profile. Each profile needs both its RAM and its physical cores:

| Profile | RAM | Physical cores | CPU budget | Tokio threads at most | Query embed batch |
| --- | --- | --- | --- | --- | --- |
| lite | below standard | — | half the logical cores | 2 | 32 |
| standard | 11 GiB | 4 | three quarters of the logical cores | 2 | 64 |
| workstation | 24 GiB | 8 | logical cores − 2 | 4 | 64 |
| server | 48 GiB | 16 | logical cores − 1 | 4 | 64 |

Profiles change only threads and batching. Models, reranking, the reader and the verifier come from the pipeline file on every tier (`docs/devlog/M20.md`).

The startup banner prints the choice (`profile   lite (auto) ...`), and `GET /v1/system` and the Settings screen show it in full. To pick one yourself, the first of these wins:

1. `lumen --profile standard serve ...`
2. `LUMEN_PROFILE=standard` in the environment
3. `LUMEN_PROFILE=standard` in `.env`
4. detection

A single setting can still be pinned on top of any profile with `LUMEN_CPU_BUDGET`, `LUMEN_ONNX_THREADS`, `LUMEN_ORT_POOL`, `LUMEN_LATENCY_BUDGET_MS` or `LUMEN_VECTOR_BITS`; the pinned names are listed under `profile.overrides` in `/v1/system`. Inside a container with a memory limit, detection reads the cgroup limit, not the host's RAM. Force `lite` when other heavy processes share the machine, since the tiers look at total RAM, not free RAM.

### Access groups

API keys belong to groups, and each collection lists the groups that may read it. A collection with no groups is open to every key. That is the default, so a server upgraded from before groups existed behaves as it did: each collection starts open and each existing key is given the group `*`, which reads everything and may manage keys. Requests without a key (loopback with no keys yet), the CLI and MCP over stdio act as the owner and see everything.

```
./target/release/lumen key create hr-bot --groups hr
./target/release/lumen key create eng-bot --groups eng,docs
./target/release/lumen key groups <key id or prefix> hr,legal
./target/release/lumen collection groups handbook hr
./target/release/lumen collection list
./target/release/lumen collection groups handbook ""
```

The last line clears the list and opens the collection again. `POST /v1/keys` takes the same groups (`{"name": "hr-bot", "groups": ["hr"]}`); a key made without groups reads only open collections.

A key outside a collection's groups gets the same RFC 7807 `404` for that collection as for one that does not exist, so a name cannot be probed. The filter covers the collection list, search (`/v1/retrieve`), ask (`/v1/query`), the OpenAI-compatible `/v1/models` and `/v1/chat/completions`, every MCP tool, and the documents, indexes, traces, jobs, eval sets and experiments that belong to a hidden collection. The key routes and the global calibration need the owner or an admin key in group `*` and answer `403` otherwise.

Each key also has a role (ADR 0018):

| Role | May |
|---|---|
| `reader` | List, search, ask, read traces, jobs, eval results and the Observatory. |
| `editor` | Also create collections, upload, ingest URLs, write eval sets and labels, run and promote experiments. |
| `admin` | Also change collection settings and calibration, and ingest from a server path or git repository. With group `*` it manages keys. |

```
./target/release/lumen key create chat-bot --groups hr --role reader
./target/release/lumen key role <key id or prefix> editor
```

A new key is `admin` when its groups include `*` and `editor` otherwise; `"role"` in `POST /v1/keys` sets it. The upgrade makes existing `*` keys admin and all others editor. A collection created by a key outside `*` is readable by that key's groups only. A role that is too low answers `403` naming the role needed; a hidden collection still answers `404`.

Groups decide which collections a key can read. They do not hide single documents inside a collection: put documents with different readers in different collections.

Changes made through the API (every non-`GET` request that passes authentication) land in the audit log with the key id, method, path and status, never the body:

```
./target/release/lumen audit --limit 20
```

Over HTTP it is `GET /v1/audit`, for the owner or an admin key in group `*`. The log grows by one row per change and is not pruned; it lives in `lumen.db` and is copied by any backup of it.

## 1. Provider keys (10 minutes)

1. `cp .env.example .env`
2. Create free-tier keys at Groq, Google AI Studio (Gemini) and OpenRouter, and put them in `.env` (`GROQ_API_KEY`, `GEMINI_API_KEY`, `OPENROUTER_API_KEY`). `.env` is ignored by git; never commit keys.
3. Restart `lumen serve`. Settings → LLM providers should show them as `configured`.
4. Allow hosted models for the public corpora only: Settings → Data policy → `rust` → remote allowed. Leave your own collections on `local_only`.

Free-tier models retire often. The models in `configs/providers.yaml` were checked with a JSON prompt on 2026-11-14:

| Provider | Model | Note |
| --- | --- | --- |
| groq | `qwen/qwen3.8-27b` | under 1 s; `openai/gpt-oss-20b` also works |
| gemini | `gemini-3.5-flash-lite` | `gemini-3.8-flash` and `gemini-flash-latest` timed out |
| openrouter | `nvidia/nemotron-3-ultra-550b-a55b:free` | the Gemma `:free` models were rate-limited |

To list what a key can reach, call the provider's OpenAI-compatible `GET /models`. `.env` accepts `KEY=value`, `KEY="value"` and a trailing `;`.

## 2. Synthetic test sets and the real leaderboard (a few days of background running)

```
cd python
uv run lumen-lab testset --collection rust --name rust-synth-300 --provider groq --size 300
uv run lumen-lab testset --collection rmcp --name rmcp-synth-300 --provider gemini --size 300 --public rust rmcp
uv run lumen-lab stage1 --collection rust --eval-set rust-synth-300 --name rust-synth-stage1 --rerank
uv run lumen-lab calibrate --experiment rust-synth-stage1
```

The runner is resumable; rerun the same command after a rate-limit stop. Then review at least 10% of each set in Lab → Test sets (about an hour); the rejection rate is recorded there.

## 3. Sixty real questions (4–5 hours)

Write questions modelled on what people actually ask about Rust. For each one:

1. Ask it in the web app (Ask screen).
2. Promote the trace: `./target/release/lumen lab promote <trace id> --eval-set rust-real-60`.
3. In Lab → Test sets, select `rust-real-60`, fix the gold span with the span picker and accept.

These questions are the final exam: never use them for training.

## 4. Label 100 claims (about 2 hours)

```
cd python
uv run lumen-lab label
uv run lumen-lab bakeoff --claims ../benchmarks/labels/claims-human.jsonl --name verifier-bakeoff-human
```

Each claim is judged only against its passage, with the rules of the hosted judge prompt (`configs/prompts/judge.md`), which `label` prints first:

- `s` supported: every part is in the passage or follows directly from it. Paraphrase counts.
- `p` partial: one part is in the passage, another part is not mentioned.
- `u` unsupported: nothing is in the passage, or any part contradicts it. A changed number, date, name, version or organization is a contradiction, and so is "all", "always" or "never" where the passage says "some", "many" or "usually".

The hosted judge labels the same claims with that prompt and reports κ against the labels in the file, so on `claims-human.jsonl` it measures judge–human agreement:

```
uv run lumen-lab judge-claims --claims ../benchmarks/labels/claims-human.jsonl --provider groq-oss
```

Verdicts are cached and resumable (`python/runs/judge/`), and the report goes to `benchmarks/results/judge-claims-human-<provider>.md`. It also counts malformed replies and quoted evidence that does not appear in the passage.

`label` is resumable (`q` or end of input stops). If κ for every small model falls below 0.6 on your labels, ADR 0012 says the hosted judge takes the offline role; update the ADR with the result.

After labelling, read again every claim where the hand label differs from the construction label, the judge or the verifier, against the rules above. Write corrections to a separate file that keeps `original_label` and a reason per change, and score both files (the 2026-11-20 labels are in `benchmarks/labels/claims-human-adjudicated.jsonl`). `bakeoff --scores python/runs/bakeoff/claims-human-scores.jsonl` reuses the verifier scores, and `judge-claims` reuses cached replies.

## 5. Fine-tune the embedder on Kaggle (about an hour, mostly waiting)

```
cd python
uv run lumen-lab training-data --collection rust --eval-set rust-synth-300
```

1. Upload `data/training/rust/` as a private Kaggle dataset named `lumen-training`.
2. Import `python/notebooks/finetune-embedder.ipynb`, enable a T4 GPU and internet, run all.
3. Download `bge-small-lumen-onnx/` and `results.json` from the notebook output into `.models/bge-small-lumen-onnx/`.
4. Check parity (float model, cosine ≥ 0.999 expected):
   ```
   uv run lumen-lab parity --model onnx:../.models/bge-small-lumen-onnx --reference ../.models/bge-small-lumen-onnx/reference.npz --strict
   ```
5. Add a pipeline that uses it (copy `configs/pipelines/default.yaml` to `tuned.yaml`, set `embedder: onnx:.models/bge-small-lumen-onnx`), ingest, and compare on the real questions:
   ```
   ./target/release/lumen ingest data/corpora/rust-book --collection rust --pipeline tuned
   uv run lumen-lab stage1 --collection rust --eval-set rust-real-60 --name rust-real-tuned
   uv run lumen-lab umap --index <tuned index id>
   ```
6. Optional: publish to the Hugging Face Hub with the last notebook cell (`HF_TOKEN` as a Kaggle secret).

### Corpus-adapted run

The second run gained nothing on documents it never saw, and 5.4 points of hybrid recall on unseen questions about documents it had adapted to (`docs/devlog/M5.md`). A served corpus is always known in advance, so this run adapts to all of it: heading and cloze pairs come from every document, test documents included. Eval questions from the dev and test splits are still never trained on, and the result is reported as adaptation to a known corpus, not as generalisation.

```
cd python
uv run lumen-lab training-data --collection rust --eval-set rust-synth-300 --adapt --out ../data/training/rust-adapted
```

This writes 2,908 pairs (2,643 self-supervised from all documents, 184 synthetic train questions; 25 dev and 56 test questions held out) and 3,488 corpus chunks.

1. Upload `data/training/rust-adapted/` as a new version of the private Kaggle dataset `lumen-training`, run the notebook as above (T4, internet on, run all).
2. Download `bge-small-lumen-onnx/` and `results.json` into `.models/bge-small-lumen-adapted-onnx/`, and check parity:
   ```
   uv run lumen-lab parity --model onnx:../.models/bge-small-lumen-adapted-onnx --reference ../.models/bge-small-lumen-adapted-onnx/reference.npz --strict
   ```
3. Copy `configs/pipelines/tuned.yaml` to `adapted.yaml`, set `name: adapted` and `embedder: onnx:.models/bge-small-lumen-adapted-onnx`, and index:
   ```
   ./target/release/lumen ingest data/corpora/rust-book --collection rust --pipeline adapted
   ```
4. Measure against the base index on the same questions as v2:
   ```
   uv run lumen-lab stage1 --collection rust --eval-set rust-synth-300 --name rust-synth-adapted --indexes default-context adapted --splits test
   uv run lumen-lab stage1 --collection rust --eval-set rust-learner-60 --name rust-learner-adapted --indexes default-context adapted
   ```
   Quote the paired intervals from these runs whatever they show.
5. Make an index the collection's default (done for `rust` on 2026-11-20 with `adapted`, after the owner's questions showed +0.094 recall@2k; `docs/devlog/M5.md`). With the server running:
   ```
   curl -X PATCH http://127.0.0.1:7700/v1/collections/<collection id> -H 'content-type: application/json' -d '{"default_index_id":"<index id>"}'
   ```
   `GET /v1/collections/rust/indexes` lists the ids; to switch back, send the `default-context` index id the same way. Queries that name an index are unaffected.

## 6. Repository settings

1. In Settings → Actions → General, allow GitHub Actions to create and approve pull requests (release-please needs it).
2. Add a description, topics and the demo link on the repository page.
3. Publish the user guide and the recorded demo: make the repository public (Settings → General → Danger Zone → Change visibility), then in Settings → Pages set Source to **GitHub Actions**, and run the `docs` workflow (Actions → docs → Run workflow). The guide is served at `https://<owner>.github.io/lumen/` and the demo at `/lumen/demo/`. GitHub Pages is not available for private repositories on a free plan; until both steps are done the `docs` workflow fails at `configure-pages` with "Resource not accessible by integration".

## 7. Docker

Built and smoke-tested here on 2026-11-17: image `lumen:local`, 229 MB, release build in 12 min 23 s with WSL capped at 2 GB by `%UserProfile%\.wslconfig`.

```
docker compose -f deploy/docker-compose.yml up --build
docker compose -f deploy/docker-compose.yml exec lumen lumen ingest /corpora/rust-book --collection rust
```

- The server and runtime stages use Debian trixie (`rust:1.92-trixie`, `debian:trixie-slim`). The prebuilt ONNX Runtime that `ort` links needs glibc 2.38 or newer and a recent libstdc++; on bookworm the link fails on `__isoc23_strtoll`. `ort` 2.0.0-rc.15 also needs rustc 1.92.
- Compose reads `../.env` with its own parser, which rejects a trailing `;` (`KEY="value";`). Lumen accepts that form, Compose does not: keep `.env` to `KEY=value` or `KEY="value"` lines or the stack does not start.
- Stop `lumen serve` first, or map another host port: compose binds 7700.
- In Git Bash, set `MSYS_NO_PATHCONV=1` before `docker run -v ...:/corpora`, or the container path is rewritten to a Windows path.

Smoke test (`docker run` with the `lumen-data` and `lumen-models` volumes and `data/corpora` mounted read-only):

| Step | Result |
| --- | --- |
| Ingest `rust-book` | 1,724 chunks in 227 s, including the first model download |
| `lumen query "how do lifetimes work" --collection rust` | 5 hits in 542 ms |
| Container memory after ingest | 12–41 MiB idle (`docker stats`) |

The build cache (9.2 GB) was pruned afterwards; Docker's virtual disk does not shrink on its own.

## 8. Demo

1. `cd python && uv run lumen-lab export-replay rust`
2. `pnpm --dir web build:replay`; the static site in `web/dist` runs without a backend (any static host).
3. Record the demo video.
