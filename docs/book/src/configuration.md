# Configuration

Lumen reads YAML from a `configs/` directory and settings from the environment. A `.env` file next to the `configs/` directory is loaded at start; variables already set in the environment win.

## lumen.toml

`lumen init --preset lite` writes a `lumen.toml` in the working directory; `lite`, `standard`, `workstation` and `server` are the presets. Lumen reads `./lumen.toml` when it exists, or the file named by `--config FILE` or `LUMEN_CONFIG`; a named file that does not exist is an error.

```toml
profile = "lite"
data_dir = "C:\\lumen\\data"
cpu_budget = 4
```

The file holds `key = value` lines and `#` comments, nothing else: no tables, no arrays; a dot is part of the key name. Strings are double-quoted with `\\` and `\"` as the only escapes. A BOM and CRLF line ends are accepted.

| Key | Type | Variable |
| --- | --- | --- |
| `profile` | `lite`, `standard`, `workstation` or `server` | `LUMEN_PROFILE` |
| `accel` | `none` or `cuda` | `LUMEN_ACCEL` |
| `data_dir` | string | `LUMEN_DATA_DIR` |
| `configs_dir` | string | `LUMEN_CONFIGS_DIR` |
| `pipeline` | string | `LUMEN_PIPELINE` |
| `llm_provider` | string | `LUMEN_LLM_PROVIDER` |
| `host` | string | `LUMEN_HOST` |
| `cpu_budget` | integer 1 to 256 | `LUMEN_CPU_BUDGET` |
| `onnx_threads` | integer 1 to 256 | `LUMEN_ONNX_THREADS` |
| `learning.capture_verify` | `true` or `false` | `LUMEN_LEARNING_CAPTURE_VERIFY` |
| `learning.adapter` | `true` or `false` | `LUMEN_LEARNING_ADAPTER` |
| `learning.catch_up` | `true` or `false` | `LUMEN_LEARNING_CATCH_UP` |
| `learning.explore` | `true` or `false` | `LUMEN_LEARNING_EXPLORE` |
| `learning.project_ranking` | `true` or `false` | `LUMEN_LEARNING_PROJECT_RANKING` |
| `learning.display` | `true` or `false` | `LUMEN_LEARNING_DISPLAY` |
| `learning.check_again` | `true` or `false` | `LUMEN_LEARNING_CHECK_AGAIN` |
| `learning.retention_days` | integer 0 to 36500 | `LUMEN_LEARNING_RETENTION_DAYS` |
| `proxy.collections` | quoted comma list | `LUMEN_PROXY_COLLECTIONS` |
| `proxy.max_passages` | integer 1 to 256 | `LUMEN_PROXY_MAX_PASSAGES` |
| `proxy.budget_tokens` | integer 64 to 32000 | `LUMEN_PROXY_BUDGET_TOKENS` |
| `proxy.on_not_found` | `"pass"` or `"answer"` | `LUMEN_PROXY_ON_NOT_FOUND` |

`learning.check_again` checks changed sentences again with a checker on this computer. It never sends them to a hosted model, so with a hosted judge as the checker these jobs fail and say why.

Secrets do not belong in the file: a key ending in `_key` or `_token` is refused. An unknown key, a wrong type, a value out of range or a duplicate key stops Lumen with exit 2 and names the line and the key.

A flag wins over the environment, the environment over `lumen.toml`, `lumen.toml` over `.env`, and `.env` over the default. `lumen config show` prints each setting with its value and where it came from (`flag`, `env`, `lumen.toml`, `.env`, `auto` or `default`); `--json` prints the same as JSON. Secrets show as `set` or `unset`, never their value.

`lumen doctor` checks the config file, the hardware profile, that the data folder is writable, that the verifier and cascade weights are downloaded, the available memory, and that the proxy token differs from the upstream key. Each failed check prints its fix; the exit code is 1 when a check fails. `--json` prints `{ok, checks}`.

## Hardware tiers

The hardware profile is the tier of every feature that scales with the machine. `--profile`, `LUMEN_PROFILE` and `profile` in `lumen.toml` pick it; without one, Lumen takes the highest tier whose floors both hold (a 64 GiB machine with 4 cores is `standard`, and unknown RAM is `lite`).

| Tier | Total RAM at least | Physical cores at least |
| --- | --- | --- |
| `lite` | none | none |
| `standard` | 11,264 MiB | 4 |
| `workstation` | 24,576 MiB | 8 |
| `server` | 49,152 MiB | 16 |

A GPU is not a tier. `--accel none|cuda`, `LUMEN_ACCEL` and `accel` in `lumen.toml` (in that order of precedence, then detection) name the accelerator. `none` forces the CPU path on any machine. Detection reports `cuda` only when the linked ONNX Runtime lists the CUDA provider, which no shipped binary does; `--accel cuda` skips that check and asks the driver directly. VRAM comes from `nvidia-smi` with a 2-second timeout; with several GPUs the first one it lists is used, and an unreadable answer counts as no GPU, so nothing is promoted. A failed GPU call, or a missing `nvidia-smi`, falls back to the CPU path of the same tier and prints the reason once; it is never an error. An invalid `LUMEN_ACCEL` is ignored with a message.

GPU-bound work reads the effective class: the larger of the profile and the class of the VRAM (6,144, 12,288 and 24,576 MiB give `standard`, `workstation` and `server`), and only when the host has at least 8,192 MiB of RAM. A machine detected as `lite` stays `lite` for everything CPU-bound, with or without a GPU.

`lumen profile` prints the profile and where it came from, the accelerator, the effective class, the learning envelope and the profile's runtime settings; `--json` prints `{profile, source, accelerator, effective_class, envelope, base, settings}`.

| Learning envelope | `lite` | `standard` | `workstation` | `server` |
| --- | --- | --- | --- | --- |
| Job RAM (MiB) | 5,800 | 9,000 | 20,000 | 40,000 |
| Job CPUs | 4 | 4 | 8 | 16 |
| Parallel jobs | 1 | 1 | 2 | 4 |
| Checker base | `nli-deberta-v3-xsmall` | `-small` | `-base` | `-large` |
| Trusted labels per job | 2,000 | 5,000 | 20,000 | 50,000 |
| Rehearsal pairs per job | 2,000 | 5,000 | 20,000 | 20,000 |
| Candidates before the gates | 1 | 1 | 3 | 5 |
| Trigger-scan tokens | 3 | 3 | 12 | 48 |

`benchmarks/capeval/capped.sh --tier <name>` runs a command under a tier's RAM and CPU envelope; without `--tier` it is the `lite` envelope, as before. `lumen-lab capeval adapter --tier <name>` compares a tier's learner with the rivals, and `lumen-lab capeval tiers` compares tiers with each other; without a tier the evaluation runs `lite`.

## Environment

| Variable | Default | What it sets |
| --- | --- | --- |
| `LUMEN_ACCEL` | detected | `none` or `cuda`. Same as `--accel`. See [Hardware tiers](#hardware-tiers). |
| `LUMEN_DATA_DIR` | `./.lumen` | SQLite database, indexes, scratch space. Same as `--data-dir`. |
| `LUMEN_BACKUP_DIR` | unset | A folder outside the data directory. When it is set, `lumen serve` saves a [daily backup](operations.md#daily-backup) there. |
| `LUMEN_CONFIGS_DIR` | found by searching upwards from the working directory and the binary | Pipelines, prompts and providers. |
| `LUMEN_MODELS_DIR` | `~/.cache/lumen/models` | Downloaded ONNX models. |
| `LUMEN_TAGGER` | unset | A token tagger that adds name and address redactions before claims are shared: `onnx:<folder>`, or a folder name under `taggers/` in the models directory. If it is set and cannot load or run, nothing is shared. See [learned redaction](cli.md#learned-redaction). |
| `LUMEN_WEB_DIR` | `web/dist` next to `configs/` | The built web app. Without it the server answers the API only. |
| `LUMEN_PIPELINE` | `default` | Pipeline for new collections. |
| `LUMEN_LLM_PROVIDER` | unset | Moves the named provider to the front of the order. A `named_only` provider joins the order when it is named here. |
| `LUMEN_NO_LLM` | off | `1` or `true` lets no LLM, local or hosted, read any collection; answers are extractive. Same as `--no-llm`. See [no-LLM mode](security.md#no-llm-mode). |
| `LUMEN_REQUIRE_AUTH` | off | `1` or `true` requires a bearer key even before one exists. |
| `LUMEN_RATE_PER_MINUTE` | `600` | Token-bucket rate limit per key, or per client address without keys. A burst of a quarter of the rate (at least 10) passes at once; over it the answer is `429` with `Retry-After`. |
| `LUMEN_ONNX_THREADS` | the profile's CPU budget less the async and parallel worker threads | Threads per ONNX session. The budget is half the logical cores on `lite`; async workers take a quarter of it (1 to 2, up to 4 on `workstation` and `server`) and parallel workers an eighth (at least 1). |
| `LUMEN_VERIFY_REPLICAS` | 1 | Verifier ONNX sessions, 1 to 4. A request takes the first free one, so verification runs in parallel at the cost of one more copy of the model in memory per session. |
| `LUMEN_VECTOR_BACKEND` | `flat` | `flat` keeps vectors in SQLite; `qdrant` uses Qdrant at `QDRANT_URL`. |
| `GROQ_API_KEY`, `GEMINI_API_KEY`, `OPENROUTER_API_KEY`, `ANTHROPIC_API_KEY`, `OPENAI_API_KEY` | unset | Keys for the hosted providers in `providers.yaml`. |

## Claim capture

Every sentence that an answer, a `POST /v1/verify` request or a `lumen proxy` reply checks is stored as one claim row in the local database: the sentence, its evidence spans, the verdict, the scores and the models that produced them. `GET /v1/traces/{id}` returns the rows as `claim_rows`. Nothing is sent anywhere, and every review label is stored with consent `local`, which means not shared.

Each row also records two probabilities of being picked for review. The audit probability is the same for every claim. The active probability is `min(1, beta * q)`, where `q` is the weighted sum of the signals below. The pick itself is derived from the claim id, so it can be reproduced from the row.

| Signal in `q` | Value |
| --- | --- |
| Tier disagreement | 1 if a cascade escalated the sentence and the accurate tier's verdict differs from the fast tier's. Both are kept in the row's `scores` as `fast` and `accurate`. |
| Uncertainty | `1 - abs(2p - 1)`, where `p` is the support probability: 1 at 0.5, 0 at 0 or 1. |
| Inline dispute | 1 if a user disputed the claim with `POST /v1/claims/{id}/judgements`. |
| Answer feedback | 1 after `wrong` or `wrong_source` feedback on the trace. |

| Variable | Default | Meaning |
| --- | --- | --- |
| `LUMEN_AUDIT_P` | `0.02` | Audit inclusion probability, 0 to 1. |
| `LUMEN_ACTIVE_BETA` | `0.1` | `beta` in the active probability. |
| `LUMEN_ACTIVE_WEIGHT_DISAGREEMENT` | `1` | Weight of tier disagreement. |
| `LUMEN_ACTIVE_WEIGHT_UNCERTAINTY` | `1` | Weight of uncertainty. |
| `LUMEN_ACTIVE_WEIGHT_DISPUTE` | `1` | Weight of an inline dispute. |
| `LUMEN_ACTIVE_WEIGHT_FEEDBACK` | `1` | Weight of non-helpful answer feedback. |

### Review queue

A claim a user disputes or confirms inline, a claim drawn into the audit or active stream, and a claim with non-helpful feedback wait in a blind review queue. `GET /v1/review/next` serves the next one to the caller without its verdict, score, model or any other reviewer's judgement. The order is audit, then active, then nominated claims, and a reviewer never receives a claim they judged inline. A share of the queue is planted controls: mutations of supported claims (entity, number, date or negation swaps) and sentences quoted from a cited span. Controls look like any other item, are graded on the server, and are kept for the label model; the reply to a label never says whether an item was a control. A control is never built from a claim the reviewer asked. A negative control is only kept when the token it introduces, and the mutated sentence as a whole, appear nowhere in the sources shown with it, and a quoted sentence is never one the reviewer already labelled.

A control judgement is stored on the base claim's `claim_id` with `label_type = control` and `stream = control`; its item, planted kind, true answer and `outcome` (`correct`, `incorrect`, `unsure`) are in `review_items`, joined through `judgements.item_id`. Anything that reads judgements as human labels must filter by `label_type`.

| Variable | Default | Meaning |
| --- | --- | --- |
| `LUMEN_REVIEW_DAILY_BUDGET` | `10` | Claims one reviewer is served a day (UTC), 0 to 1000. The owner or an admin key changes it in Settings or with `PUT /v1/review/settings`, which then overrides the variable. |
| `LUMEN_REVIEW_CONTROL_SHARE` | `0.15` | Share of served items that are planted controls, 0 to 0.5. |

### Memory and nightly consolidation

A trusted label is remembered for the pair of claim and evidence it was given on. The evidence includes each source's id, revision and span, so a new revision of a source matches nothing, and a claim with no evidence is never remembered. When a later claim of the same pair is captured, its row records the remembered verdict under `artefacts.memory` and is audit-drawn twice as often.

In answers, a remembered verdict that differs from the checker's is served only after the collection's own audit labels show that remembered verdicts beat the checker: the memory gate needs at least eight audited cases where they disagreed and the reviewer sided with memory before the first switch, and it goes back to shadow if memory later loses. A served sentence is marked "reviewed" with the date of the review; its checker score is unchanged. The Observatory's learning panel shows each collection's gate as `shadow` or `served` with its right and wrong counts. `/v1/verify`, the proxy and certified responses always keep the checker's verdict.

While `lumen serve` runs, a consolidation starts once a day at the set UTC hour, after the server has had no request for the idle time (health checks, metrics, the learning panel and the reads the web app repeats by itself do not count), on mains power (read on Linux and Windows), with enough free memory, with background work not paused and with no ingest job or index build running.

With `learning.catch_up` on (off by default), a run also starts at any hour when no run has completed in the last 24 hours, Lumen has had no request for 15 minutes and, on Windows, the keyboard and mouse have been unused for 10 minutes. This helps a computer that is off at the set hour.

A run started by `lumen serve` stops before its next step or item when a request arrives, background work is paused, the server stops, the computer changes to battery power, free memory drops below the minimum the computer has slept or an agent task or scheduled run is going; no run starts beside one. A catch-up run also stops when the keyboard or mouse is used again. Finished steps keep their results. A stopped run does not count as a completed run, and the next try is at least one hour later. A stopped nightly run is tried again until six hours after the set hour. A run also counts the learning signals of up to 20 open projects, those not looked at longest first, at most 500 of the newest signals each, and keeps one row of counts per project. The counts change nothing else and are removed with the project. Only one consolidation runs at a time, also across processes. It runs the label model, refits calibration, updates near-memory features, counts where each disagreement is routed, lists contradicting trusted claims, makes and scores probes, and records a report the Observatory shows. Its steps run in the order of design 6.7: labels, calibration, replay, re-ranker, contradictions, probes, gates. `lumen learn consolidate` runs it now, and stops early only when memory runs low.

Probes are mutated copies of trusted supported claims, kept apart from claims and judgements: they never train a model and never enter a risk estimate. Only negation probes are made, because it is the one mutation type whose human-label agreement meets the 0.97 bar (design section 6.9).

`lumen learn forget <trace>` deletes a trace with its claims, labels and signals and revokes the learned artefacts of its collection and of the whole deployment that were trained after its first label, and the re-rankers trained after its first `wrong_source` feedback or used click. The calibrations of every other collection trained after that label are revoked too, because each one starts from a fit over the labels of all collections. A learning pass or re-ranker update that is running at that moment stores nothing it learned from the deleted trace. Whether remembered verdicts are served is decided again at once, without the deleted trace. Two things stay: a loop recipe, which holds five settings read from a file and learns nothing from local labels, and the counted accuracy of each labeller, which the deleted judgements helped to set until the next consolidation or `lumen learn update` counts it again from the judgements that remain. The support counts of the passages that trace showed are cleared until the next re-ranker update counts them again from the labels that remain. A re-ranker withdrawn only because of a deletion can be staged again once it passes the gates afresh, and the update report says with `staged` whether a passing one was; `lumen learn anonymise <labeller>` removes a labeller's principal and keeps its reliabilities. `lumen learn failures [--collection <id>]` counts disagreements by routing target, rejected claims by trusted label and abstentions by reason; it opens the database read-only and prints integers only. The counts come from several reads, so a report taken while `lumen serve` writes can mix two moments.

`lumen learn export` records which traces its file holds, under the SHA-256 of the file, and a trained adapter names that hash in its `backend.json`. `lumen learn shadow set` and `lumen learn promote-adapter` refuse an adapter whose data was exported by another deployment or by an earlier version, or holds a trace that has since been deleted: export again and retrain. An adapter put in shadow by an earlier version is refused at promotion until `lumen learn shadow set` is run again. A backend whose `backend.json` has no `adapter` block counts as not trained on local data: Lumen admits it without this check, so a model trained on an export with other tools must carry that block with the `data_sha256` of the export.

`lumen learn shadow set <backend>` runs a candidate verifier adapter beside the shipped checker (design section 7, gate G5); `clear` stops it and `report` prints how often the two disagree. While `lumen serve` is idle it scores new claims of the shipped checker with both on the same evidence quotes and stores the candidate's score without showing it. The candidate never changes a verdict. A claim where they disagree is put first in the active review stream. Scoring waits while there are requests, an ingest job or index build, battery power or low memory, and it needs the candidate and the shipped checker in memory at once. `lumen learn promote-adapter <gate-report.json>` promotes a shadowed adapter when the floor sets of `lumen-lab learn gate`, the shadow report and the holdout gates G3 and G4 all pass; the label-noise charge keeps G3 closed in this version, so a deployment's own labels cannot promote one yet. A promoted adapter serves Ask, `/v1/verify`, the proxy and certification when the configured checker is the shipped one and its weights still match the pinned hash, and an alarm of the drift monitor rolls it back. An adapter trained on a larger hardware tier is taken into shadow, and promoted, only if its base is installed under `<models>/bases/<id>`, its measured resident memory fits the serving budget of this machine's profile (1,024, 2,048, 4,096 or 8,192 MiB from `lite` to `server`), a latency probe stays within a tenth of the profile's latency budget, and `--gate-report` names a passing report made on this machine and kept outside the backend directory. Otherwise it is refused with `base_missing`, `memory`, `latency` or `gate`, and the served checker does not change. The nightly job does not promote such an adapter; use `lumen learn promote-adapter`.

No labeller carries more than 25% of the label weight of a set that a learner fits on or a gate scores: `lumen learn export`, the re-ranker's training and replay queries and the adapter's held claims are each capped on their own, and the report of the run says how many labels were left out (`counts.capped`, `labeller_cap`). With fewer than four labellers the limit is an equal share, and with one labeller nothing is cut, so a deployment with a single reviewer has no protection from the cap. `lumen-lab learn gate` also appends three random rare tokens to every claim of the floor sets and fails a candidate that flips more verdicts than the shipped checker does (`--trigger-tokens`, `--trigger-seed`).

| Variable | Default | Meaning |
| --- | --- | --- |
| `LUMEN_LEARNING_EXPLORE` | off | `1` or `true` swaps neighbouring sources in answers with probability 0.05, so that opening or copying a source can train the retrieval re-ranker. |
| `LUMEN_LEARNING_PROJECT_RANKING` | off | `1` or `true` lets each project learn its own order of search results from the answers asked in it. It changes only the order of what a search already returned. A new order is tested, then watched on live answers before it is used, and an editor of the project can undo it. In this version no order passes those tests: the allowance they keep for wrong labels is larger than the error they accept. So the setting collects and tests, and the order of results stays as it is. |
| `LUMEN_LEARNING_DISPLAY` | off | `1` or `true` adds the chance that a claim is supported to traces, as a whole percentage from 1 to 99, for collections with enough audit labels. It changes no verdict. |
| `LUMEN_ORGANISE` | off | `1` or `true` turns on `GET /v1/collections/{id}/organise`: suggested topics, groups of near-copies, and sentences in related files that state different numbers or deny each other. It only suggests; no file is moved. The answer has `partial: true` when a limit was hit (20,000 chunks, 200 pairs of files, 40 chunks of a file, 20 disagreements), so an empty list then does not mean that everything was compared. Off until it beats folder names on the test folders. |
| `LUMEN_LEARNING_CHECK_AGAIN` | off | `1` or `true` checks the sentences of old answers again in the background after a document they rest on has changed. At most 200 sentences are checked for each change, the newest answers first. |
| `LUMEN_LEARNING_ADAPTER` | off | `1` or `true` opts this deployment into local adapter training; without it `lumen learn export` refuses. |
| `LUMEN_LEARNING_MEMORY` | on | `0` or `false` never serves a remembered verdict; hits are still recorded. |
| `LUMEN_LEARNING_CONSOLIDATE` | on | `0` or `false` turns the nightly and catch-up runs off. |
| `LUMEN_LEARNING_CATCH_UP` | off | `1` or `true` also starts a run when the computer is free and none has completed in 24 hours. |
| `LUMEN_LEARNING_CONSOLIDATE_HOUR` | `2` | UTC hour of the run, 0 to 23. |
| `LUMEN_LEARNING_IDLE_SECONDS` | `300` | Quiet time needed before the run. |
| `LUMEN_LEARNING_MIN_FREE_MB` | `1024` | Free memory below which the run does not start or stops. |

### Keeping and pruning

| Key in `lumen.toml` | Variable | Default | Meaning |
| --- | --- | --- | --- |
| `learning.capture_verify` | `LUMEN_LEARNING_CAPTURE_VERIFY` | `true` | Store the inputs and claim rows of `POST /v1/verify` and of `lumen proxy` replies. When off, neither stores anything. Answers from your collections are recorded either way. |
| `proxy.collections` | `LUMEN_PROXY_COLLECTIONS` | none | Collections `lumen proxy` searches for every request. See [Search your own documents](proxy.md#search-your-own-documents). |
| `proxy.max_passages` | `LUMEN_PROXY_MAX_PASSAGES` | `5` | Most passages the proxy adds to a request. |
| `proxy.budget_tokens` | `LUMEN_PROXY_BUDGET_TOKENS` | `1500` | Token budget for those passages. |
| `proxy.on_not_found` | `LUMEN_PROXY_ON_NOT_FOUND` | `pass` | `answer` replies "not found" without calling the upstream when the search finds nothing and the request has no evidence. |
| `learning.retention_days` | `LUMEN_LEARNING_RETENTION_DAYS` | `90` | Delete claim rows and signals older than this many days, and the stored traces of verify and proxy requests. `0` keeps everything. |

Per-collection calibration and cuts are learned from the audit-drawn, trusted labels. A label given in the review queue starts the step in the background, and `lumen learn update` runs it on demand; `lumen learn status` shows each collection's cuts and alarms, and `lumen learn artefacts` shows every stored artefact with its gate report. The champion cut is recorded and shown; it does not change the verdict of any answer in this version. It can only tighten: the label-noise charge (at least 0.055) is above the 5% risk cap, so no looser cut can be certified (design section 5.8). When the drift monitor alarms, the champion pointer goes back to the shipped cut and new claims of that collection are audit-drawn twice as often for 30 days. In the same step every project that uses the collection goes back to the search order it had before its last learned one, and `GET /v1/projects/{id}/learned` reports when that happened and which order was taken back, or that there was none.

The loop's own settings can be swapped as a **recipe**: the reliability prior, the acceptance and re-review cuts, the drift step and the audit rate (design section 9.4). `lumen learn recipe <file>` stages a `lumen-recipe/1` file as a challenger, and `lumen learn recipe` lists what is stored. A challenger shadows for 200 new claims or 14 days, then the next consolidation or `lumen learn update` promotes it only if it moves no deployment-wide cut, its H8 evidence says it passed, and every cut it would move passes the threshold gates on the frozen holdout. A promoted recipe is rolled back if the drift monitor alarms. It never changes the noise charge, the risk cap or any shipped verdict, and it can only raise the audit rate.

Retrieval can learn a re-ranker per collection from review labels: a small weighted sum of features added to today's score, fitted on pairs of chunks that did and did not hold confirmed evidence. Its weights start at zero, which is today's ranking, and it is served only as a champion artefact. A candidate needs a replay gate (it must order confirmed evidence above unconfirmed shown chunks in more queries than today's order loses, one-sided p below 0.025, half of the shared 0.05, read through the reusable holdout) and then the end-to-end risk gate, which reruns the checker on the re-ranked context the way an answer decides. A candidate that passes both is shadowed for 200 answers or 14 days and promoted only if the labelled queries since then show no loss; a drift alarm rolls it back. Hits the cross-encoder scored always stay above the rest; the re-ranker reorders within each group. In this version the label-noise charge (at least 0.055) is above the 5% risk cap, so that second gate refuses every candidate and the ranking never changes. `lumen learn update` and the nightly run fit and gate candidates.

Each answer stores the features of the chunks it retrieved, in the local database. Opening or copying a source in the web app is stored too. Without `LUMEN_LEARNING_EXPLORE` those two signals are never used, because clicks on an unshuffled list cannot tell position from relevance. With it, a swap changes which source is listed first, so the text an answer is written from can differ.

What a person did is also readable per project: a fact confirmed, verified, corrected, replaced or revoked, a sentence confirmed or disputed, a source opened or copied, and an earlier version of a result restored. Only answers of a project's conversations count, and feedback given with a viewer key does not; anything else, and any signal stored before an upgrade without such a link, belongs to no project. Deleting a conversation, a result, a document or a project, or forgetting a fact, removes its signals. Recording them changes no answer.

Pruning runs at start and then hourly while the server or the proxy runs. It never deletes a claim that has a review label or is part of a holdout, nor the trace and signals of such a claim. Traces of answers and retrievals are not deleted.

## Providers

`configs/providers.yaml` lists LLM endpoints in the order they are tried. Each has a `name`, `base_url`, `model` and optional `kind` (below), and either `local: true` or an `api_key_env` naming the variable that holds its key. A provider whose key is missing, or that the collection policy forbids, is skipped. A provider with `named_only: true`, such as the `mock` stand-in, is left out of the order and used only when a request, a pipeline, `--provider` or `LUMEN_LLM_PROVIDER` names it. A model is connected when a provider has its key or a local server answers at its `base_url`; with none connected, asking fails with [`no model connected`](api.md#no-model-connected). The provider `default` is the first one that can be used: a local server from this file that is not running, and has not answered since Lumen started, counts as not connected and is passed over. A provider that is connected and then fails is never replaced by another one without asking. The answer says what happened and names the next model that the policy allows, and the user decides. Hosted providers get a few retries first, local ones none. A redirect from a provider is an error and is never followed, and local providers are called directly, not through `HTTP_PROXY`, `HTTPS_PROXY` or `ALL_PROXY`. Each answer names the provider and model that wrote it.

```yaml
providers:
  - name: ollama
    base_url: http://127.0.0.1:11434/v1
    model: llama3.2:3b
    local: true
  - name: groq
    base_url: https://api.groq.com/openai/v1
    model: qwen/qwen3.8-27b
    api_key_env: GROQ_API_KEY
```

### Connections added while Lumen runs

The owner, or an admin key in group `*`, can add, change and remove connections through [`/v1/connections`](api.md#connections) without a restart. They come before the providers of this file, in the order they were added, and one that failed its test is used only when it is named by its id. The key is kept in the keychain of the computer ([ADR 0030](https://github.com/erdilatifi/lumen/blob/main/docs/adr/0030-connection-keys-in-the-keychain.md)). `lumen serve` loads the saved connections in the background right after it starts. Until a connection is loaded, and when its key cannot be read from the keychain, the default is the next provider that the policy allows, and `GET /v1/connections` shows the reason in `problem`. The other commands, such as `lumen ask`, use only this file and the environment.

An address given for a connection must be a public `https` address, or a server on this computer, which only the owner may connect. A model server elsewhere in your own network has to be listed in this file.

### Provider kinds

`kind` picks the wire format. It defaults to `openai`, which covers any OpenAI-compatible server (Groq, OpenRouter, vLLM, llama.cpp, LM Studio, Ollama's `/v1`, Gemini's OpenAI endpoint). Keys are read only from the variable named in `api_key_env`; they never go in the file. At OpenAI's own address every model gets the token limit as `max_completion_tokens` and is sent `store: false`, which asks OpenAI not to keep the completion. `openai_effort` names a `reasoning_effort` for each model, for example `openai_effort: {gpt-6-luna: none}`. A model listed there gets that effort; a model not listed gets no `reasoning_effort`. The temperature is sent only to a model whose effort is `none`. All of this is sent only when `base_url` is `https://api.openai.com/v1`: your own server or proxy gets the plain form. For another address of OpenAI itself, such as a regional one, put the same address in `openai_address`. This route has not yet been tried with the real service, so the shipped `openai` entry is `named_only`: a key in `OPENAI_API_KEY` alone does not send anything there. A tested connection, or `LUMEN_LLM_PROVIDER=openai`, turns it on.

| `kind` | Request | Key header | Notes |
| --- | --- | --- | --- |
| `openai` | `POST {base_url}/chat/completions` | `Authorization: Bearer` | Default. |
| `anthropic` | `POST {base_url}/messages` | `x-api-key`, plus `anthropic-version: 2026-10-21` | System messages become the top-level `system` field. No `temperature` is sent. |
| `gemini` | `POST {base_url}/models/{model}:streamGenerateContent?alt=sse` | `x-goog-api-key` | System messages become `systemInstruction`; `assistant` turns are sent as `model`. |
| `ollama` | `POST {base_url}/api/chat` | none (bearer if a key is set) | Native NDJSON stream; `max_tokens` is sent as `options.num_predict`. |
| `azure` | `POST {base_url}/openai/deployments/{model}/chat/completions?api-version={api_version}` | `api-key` | `model` is the deployment name; `api_version` defaults to `2024-10-21`. |

```yaml
providers:
  - name: anthropic
    kind: anthropic
    base_url: https://api.anthropic.com/v1
    model: claude-opus-5-5
    api_key_env: ANTHROPIC_API_KEY
  - name: gemini-native
    kind: gemini
    base_url: https://generativelanguage.googleapis.com/v1beta
    model: gemini-3.5-flash-lite
    api_key_env: GEMINI_API_KEY
  - name: ollama-native
    kind: ollama
    base_url: http://127.0.0.1:11434
    model: llama3.2:3b
    local: true
  - name: azure
    kind: azure
    base_url: https://my-resource.openai.azure.com
    model: my-deployment
    api_version: "2024-10-21"
    api_key_env: AZURE_OPENAI_API_KEY
```

An error event inside a stream (Anthropic `error`, an `error` object from Gemini, Ollama or an OpenAI-compatible server) ends that generation with an upstream error, so it is reported like any other provider failure.

A collection with the `local_only` policy only uses providers marked `local: true`. When a connected model fails to answer, Lumen says so in a `model_failed` event. Then, and when the policy keeps every connected model away, it gives an extractive answer: up to three quotes from the retrieved passages that best match the question, each a whole prose sentence and at most one of them a complete code line ([exact evidence](https://github.com/erdilatifi/lumen/blob/main/docs/adr/0015-exact-evidence-for-quotes-and-code-lines.md)), or an abstention when nothing matches. Hosted providers are used only for `remote_allowed` collections. A `no_llm` collection uses no provider at all ([no-LLM mode](security.md#no-llm-mode)).

## Pipelines

A pipeline in `configs/pipelines/<name>.yaml` fixes how a collection is chunked, embedded, retrieved, packed, answered and checked. An index records the pipeline it was built with, so changing chunking or the embedder means a new index; retrieval settings apply at query time. A key that Lumen does not know, such as a misspelled one, is an error that names it.

```yaml
name: default
chunker:
  kind: recursive        # recursive, fixed, semantic, code
  max_tokens: 256
  overlap_tokens: 32
  context: true          # index each chunk with its document path and heading path in front
embedder: granite-embedding-small-english-r2
retrieval:
  dense_k: 40            # candidates from the vector index
  keyword_k: 40          # candidates from the keyword index
  fused_k: 20            # kept after reciprocal rank fusion
  rrf_k: 10
rerank:
  enabled: false
  model: granite-reranker-english-r2   # also judges relevance unless verify.relevance_model is set
  top_n: 10
pack:
  budget_tokens: 2000    # evidence handed to the LLM
generation:
  provider: default
  max_tokens: 512
  temperature: 0.1
  prompt: answer         # configs/prompts/answer.md
verify:
  enabled: true
  model: nli-deberta-v3-xsmall
  strict: true
  relevance_min: 0.825   # withdraw an answer whose supported sentences do not answer the question
```

`verify.strict` (default `true`) keeps only supported sentences in the final answer and abstains when none is supported ([Concepts](concepts.md)).

`verify.relevance_min` turns on the relevance check: a cross-encoder scores the supported sentences against the question until one reaches the threshold, and when none does the answer is withdrawn as `off_topic`. The cross-encoder is `verify.relevance_model`, or `rerank.model` when that is unset. A threshold belongs to its model: 0.825 was fitted for `granite-reranker-english-r2` on dev questions (ADR 0019) and 0.05 for `ms-marco-minilm-l6` (ADR 0017).

`verify.cascade` sets the second model used by `assurance: "high"` on `lumen verify` and `POST /v1/verify`: `model` (default `nli-deberta-v3-small`, and it must differ from `verify.model`), `low` and `high` (default `0.3` and `0.9`, with `0 <= low < high <= 1.01`). Sentences whose first score is in `[low, high)` are judged again by `model`. The default band was chosen on the RAGTruth QA fit split (`benchmarks/cascade/band.json`), and the same rule picks the same band on the dev half of the swap set, which holds no MS MARCO text (`benchmarks/cascade/band-swaps.json`). Leaving the key out uses the defaults; standard requests never load the second model.

The repository ships `default` and `commercial`, which load only commercially cleared models ([Models and licences](models.md#commercial-use)), and `m48-default`, the default before M49, which loads `bge-small-en-v1.5` and `ms-marco-minilm-l6` and is for non-commercial research use. `tuned`, `code`, `semantic`, `fixed-256`, `recursive-512`, `recursive-bge-base` and the `probe-*` pipelines are experiment configs measured with the earlier models.

## Prompts

`configs/prompts/answer.md` is the answer prompt. It is the system message the model receives. The retrieved passages follow in the user message as numbered sources `[S1]`, `[S2]`, and the prompt tells the model to tag every sentence with them and to treat the sources as data, not instructions.
