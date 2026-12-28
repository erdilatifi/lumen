# Command line

Two programs ship: `lumen`, the Rust binary that ingests, answers and serves, and `lumen-lab`, the Python package that builds test sets and scores retrieval.

## lumen

Every command takes `--data-dir <dir>` (or `LUMEN_DATA_DIR`), default `./.lumen`.

| Command | What it does |
| --- | --- |
| `lumen ingest <source> -c <collection>` | Load a file, folder, git repository or web page into a collection. `--pipeline <name>` picks a pipeline from `configs/pipelines/`; `--policy local_only\|remote_allowed\|no_llm` sets the collection's LLM policy (default `local_only`; also changes an existing collection). `--valid-from <date>` and `--valid-until <date>` set the validity of every document in this ingest; they override `valid_from` and `valid_until` in front matter. |
| `lumen query "<question>" -c <collection>` | Retrieval only: ranked passages with scores. `-k` sets how many (default 5), `--rerank` turns the cross-encoder on, `--json` prints machine-readable output. `--as-of <date>` searches the collection as it was indexed at that time, including text that was edited later. |
| `lumen ask "<question>" -c <collection>` | A cited answer. `--provider <name>` forces an LLM provider, `--rerank`, `--json` and `--as-of` as above. With no model connected it fails with `no model connected`; a connected model that fails leaves an extractive answer. The global flag `--no-llm` (or `LUMEN_NO_LLM=1`) keeps every LLM away from document text; `--provider` is then refused. |
| `lumen serve` | HTTP API, web app and MCP endpoint. `--host` (default `LUMEN_HOST`, else `127.0.0.1`) and `--port` (default `7700`). The container image sets `LUMEN_HOST=0.0.0.0` so the process is reachable inside the container; publish it on loopback only, as in `docker run -p 127.0.0.1:7700:7700`. Prints the data, config, model and web directories it uses. `--port 0` takes a free port. `--supervised` is for a program that runs the server as its child, such as the desktop window: the address is printed on standard output when the port is bound, and the server stops when its standard input closes. `--certificate <file>` enforces a certificate on `/v1/verify` and refuses to start (exit 5) when it does not match the running configuration; `--certify <run-dir>` mounts a certification run for blind labelling at `/certify`; `--record <file>` appends every `/v1/verify` request and report to a local `lumen-record/1` log. See [lumen certify](#lumen-certify). |
| `lumen mcp` | MCP over stdio, for clients that start the server themselves. |
| `lumen mock-llm` | An offline OpenAI-compatible stand-in on port 7701. `--delay-ms` sets the per-token delay, `--fail-every <n>` fails every n-th request for testing fallbacks. |
| `lumen key create <name>` | Create an API key. The key is printed once; only its hash is stored. Creating the first key turns authentication on. |
| `lumen key list` / `lumen key revoke <id>` | List keys with their role and groups, or revoke one. |
| `lumen key create <name> --role reader` / `lumen key role <id> <role>` | Set a key's role: `reader`, `editor` or `admin` (ADR 0018). |
| `lumen backup <folder>` / `lumen restore <folder>` | Copy the data directory into an empty folder, or restore such a copy into an empty data directory. |
| `lumen update` | Say whether a newer version exists. `--apply` installs it into a folder made from a release package, `--download` only fetches and checks it, `--file <latest.json>` uses files on this computer, `--skip <version>` and `--later` put it off, `--channel preview` follows test versions. Builds without an update key say that updates are not set up (ADR 0029). |
| `lumen audit [--limit 50]` | Latest changes made through the API: who, method, path and status. |
| `lumen openapi` | Print the OpenAPI document. |
| `lumen pull [model]` | Download a model ahead of first use and check its hashes, such as `lumen pull nli-deberta-v3-xsmall` for the verifier. With no model it fetches the extractive reader `tinyroberta-squad2`. The ids are in [Models and licences](models.md). |
| `lumen proxy --upstream <url>` | An OpenAI-compatible proxy on port 7702 that verifies each reply against the evidence in its request. See [Verifying proxy](proxy.md). |
| `lumen collection list` / `lumen collection groups <collection> [groups]` | List collections, or set the comma-separated read groups of one; with no groups it is open. |
| `lumen evidence <record\|check\|export\|import>` | Build, re-check and export portable evidence records; sends nothing. See [Evidence records](evidence.md). |
| `lumen init --preset <profile>` | Write `./lumen.toml` for a hardware profile; refuses to overwrite one. See [lumen.toml](configuration.md#lumentoml). |
| `lumen config show` | Each setting, its value and its source. `--json`. Every command also takes `--config FILE`. |
| `lumen doctor` | Check the setup and print a fix for each failed check; exit 1 when one fails. `--json`. |
| `lumen verify [input]` | Check answers against the passages given with them, with no collection and no network. See [lumen verify](#lumen-verify). |
| `lumen certify <action>` | Certify a verifier configuration from blind human labels. See [lumen certify](#lumen-certify). |
| `lumen index list` | List every index with its collection, pipeline, embedder and chunk count; the collection's default index is marked `default`. |
| `lumen index rm <id>` | Delete an index: its chunks, archived chunk revisions and files under `indexes/<id>`. A collection's default index is refused. |
| `lumen gc --days 30` | Delete document revisions superseded more than `--days` ago that no test set or trace cites. |
| `lumen lab promote <trace-id>` | Turn a recorded answer into an eval case (`--eval-set`, default `promoted`). |
| `lumen lab verify-bench <claims.jsonl>` | Run the verifier bake-off over labelled claims. `--verifiers` takes a comma-separated list, `--out` writes the report. |
| `lumen lab remap <pairs.jsonl> --out <file>` | Re-anchor spans from revision N to N+1 with the anchor, the diff and both together, one JSON line per span. Input rows hold `id`, `old`, `new` and `spans`; `lumen-lab revisions` writes them. |
| `lumen lab embed <input> --out <file>` | Embed texts with a pinned model (`--model`, `--query` for query-side prefixes). Used by the Python lab. |

### lumen verify

```
lumen verify answers.jsonl --out reports.jsonl --fail-on "unsupported_rate>0.10,contradicted>0"
lumen verify --answer "The cache is flushed on stop." --passage "The cache is flushed when the server stops."
```

The input is a file, or `-` for stdin, holding one `lumen-verify/0.1` request or one per line (`docs/verify-format.md`). Ragas rows (`response`, `retrieved_contexts`, `user_input`) and DeepEval rows (`actual_output`, `retrieval_context`, `input`) are read as they are; `--map answer=<field>,passages=<field>,question=<field>` reads any other shape. `--answer` with one or more `--passage` checks a single answer and prints a table. Reports go to stdout, or to `--out`, as JSON lines (`--json` prints the single-answer report as JSON). A summary with timings, pair counts and the verdict mix goes to stderr.

`--fail-on` takes comma-separated `metric>number` or `metric>=number` terms. The metric is a verdict (`supported`, `partial`, `unsupported`, `contradicted`, `uncertain`), counting sentences over all reports, or `<verdict>_rate`, its share of checkable sentences. `--max-passages`, `--max-sentences` and `--max-bytes` override the request limits. The verifier is the active pipeline's `verify.model`.

`--assurance exact` sets `options.assurance` on every request: a sentence is `supported` only when its words appear verbatim in a passage and no context rule fires; anything else is `uncertain` with `not_verbatim` or a `context_*` reason. The model is not opened, so exit code 3 cannot happen. The human view prints held sentences as `[unverified] <text>`. `uv run lumen-lab exact-recheck --requests <file> --reports <file>` (from `python/`) re-derives the reports in Python and exits 1 on any difference.

`--assurance high` runs the pipeline's `verify.model` first and sends every sentence whose score falls in the band `[verify.cascade.low, verify.cascade.high)` to `verify.cascade.model` (default `nli-deberta-v3-small` on `[0.3, 0.9)`). That model is loaded on first use, at most once per run, and only after a memory check: it must have four times its weight size plus 384 MB free. When it is not downloaded the run exits 3; when it does not fit it exits 4; it never falls back to the small model. Each report records `verifier.escalation` with the band, the count escalated and the large model's weight hash, and each escalated sentence names its `backend`.

`--stdio` keeps one verifier loaded and answers requests over pipes, for programs that call it many times (the Python package `lumen-verify` runs it this way). Each line on stdin is one `lumen-verify/0.1` request; each answer is one line on stdout: the report, or `{"error": {"kind", "message"}}` for a request that cannot be checked, after which the process keeps reading. The model is opened on the first request that needs it. It exits 0 when stdin closes. `--assurance` and the limit flags apply to every request; `--out`, `--fail-on` and the single-answer flags do not.

| Exit code | Meaning |
| --- | --- |
| 0 | Done, and no `--fail-on` term is true |
| 1 | A `--fail-on` term is true; the reports are still written |
| 2 | Input error. Every line is checked before any is verified; the problem is printed on stderr as problem JSON naming the line, and nothing is written |
| 3 | The verifier is not downloaded or does not load. The message names the models folder (`LUMEN_MODELS_DIR`) and `lumen pull <id>`; nothing is downloaded. See [Troubleshooting](troubleshooting.md#missing-model) |
| 4 | `--assurance high` only: the cascade model does not fit in free memory. The message gives the need and the free memory in MB |
| 5 | `--certificate` only: the certificate does not match this configuration, does not cover the requested assurance, is not certifiable, or does not load. Problem JSON with type `verify/certificate-stale` or `verify/certificate-refused` is printed on stderr, and nothing is written |
| 6 | The verifier failed on a sentence. Problem JSON with type `verify/backend-failed` is printed on stderr and nothing is written: no sentence gets a verdict from a check that did not run |

### lumen certify

```
lumen serve --record answers.record.jsonl
lumen certify sample --from-log answers.record.jsonl --out runs/cert-1
lumen certify build runs/cert-1
lumen serve --certify runs/cert-1
lumen certify status runs/cert-1
lumen certify issue runs/cert-1
lumen verify answers.jsonl --certificate runs/cert-1/certificate.json
lumen certify monitor init runs/cert-1 --label-rate 20
lumen certify monitor add runs/cert-1 runs/stream-1
lumen serve --certificate runs/cert-1/certificate.json --monitor runs/cert-1/monitor.json
```

| Action | What it does |
| --- | --- |
| `sample --out <dir>` | Draw answers uniformly into a new run directory, from a collection's stored traces (`--collection`) or from a `serve --record` log (`--from-log`). `--preset certified\|high` (default `certified`), `--answers` overrides the preset's sample size, `--seed` fixes the draw (a random seed is recorded in `run.json`), `--assurance` names the assurance the certificate binds to, `--natural <jsonl>` adds known unsupported sentences as natural controls |
| `build <dir>` | Verify the sampled answers with the running configuration and write the blind items, with planted synthetic and natural controls at a random share capped at 20% |
| `issue <dir>` | Read both reviewers' labels, take the union of their flags, and write `certificate.json` and `disagreements.jsonl`. `--prior <dir>` adds earlier runs' controls to the miss-rate estimate. Prints the threshold and released share, or "not certifiable at α = …" with the α the same data would certify |
| `status <dir>` | Items done and seconds per item for each reviewer; once issued, the certificate and one `monitor:` line: `unmonitored` (no `monitor.json`, no labels yet, or the stream is stale), `healthy` with labels, flags and the e-value, or `alarm` with the label and date it fired |
| `monitor init <dir> --label-rate <r>` | Start `monitor.json` for the run's certificate. `r` is the number of labels per day the stream will deliver. Prints θ₀, the alarm e-value, the false-alarm bound, and the stated delay: the window in labels over `r` days |
| `monitor add <dir> <batch>` | Add a labelled run sampled after the certificate (built with the same binding, no request already used) to the stream, update the e-process and print the monitor line. Warns when the batch missed more controls than the certificate's bound |

Two reviewers label every item in the web app at `/certify` (keys: `j`/`k` move between sentences, `f` flags, `n` or Enter saves and goes on, `p` goes back, `?` lists the keys). Items come in each reviewer's own order and carry no verdict, score or control marker. Flags are final: the union of both reviewers decides.

`certificate.json` binds to the verifier, the SHA-256 of its weights file (`model.onnx`; external data files are [checked when the model loads](models.md#weight-checks) but are not part of the certificate), its calibration, the mode, the uncertain margin, the assurance and the cascade escalation, and records the estimated miss rate m_u with its assumption. `lumen verify --certificate` and `lumen serve --certificate` release only the sentences at its threshold and add a `certificate` field to each report; a mismatch is exit 5 on the command line and a refusal to start for the server. The `--record` log stays on the local disk and is written only when the flag is set.

`--monitor <monitor.json>` (with `--certificate`) watches the stream on `verify` and `serve`. A monitor bound to another certificate, or one whose stored state does not replay from its outcomes, is exit 5 or a refusal to start. While the monitor is in alarm, `--on-alarm` decides what is released: `abstain` (the default, announced with a notice when the flag is not set) releases nothing, `exact` releases only verbatim quotes and marks the report not released under the certificate, `annotate` releases as usual and says so in the report. Every report then carries `certificate.monitor` with the state. Without a label stream the state is `unmonitored`, never `healthy`. The server reloads `monitor.json` when the file changes.

### lumen certify corpus

A developer tool for the [corpus certificate](statistics.md#certifying-what-was-not-read): no passage of a collection contradicts a claim, although only a few were read.

```
lumen certify corpus start wiki-1 --collection wiki --claims claims.jsonl
lumen certify corpus issue wiki-1 --judgements ana.jsonl --judgements ben.jsonl
lumen certify corpus status wiki-1
lumen certify corpus check wiki-1 "The bridge opened in 1932."
lumen certify corpus watch wiki-1 --claims later.jsonl --judgements later-ana.jsonl --judgements later-ben.jsonl
```

| Action | What it does |
| --- | --- |
| `start <name>` | Score every passage of the collection named with `--collection` for each claim, read the best ones with the checker (`--budget`, default 50), and write `items.jsonl` for the reviewers. It holds the claims without their purpose or whether they are controls. `--preset certified\|high` |
| `issue <name>` | Issue `certificate.json` from the judgements of exactly two reviewers. A name is issued once |
| `status <name>` | Compare the certificate with the running setup and the collection, save its state and print `valid`, `aged` or `withdrawn` with the bound it was issued with, the target and the reasons. For `aged` it adds that the bound is not proven for the changed corpus |
| `check <name> <claim>` | Do the same, then check one claim: certified, contradicted by a named passage, or undetermined. A withdrawn certificate is exit 5 |
| `watch <name>` | Do the same, then add judged claims to the drift alarm |

A line of the claims file is `{"text": …, "purpose": …}`. The purpose is `calibration` (the pilot, with at least 10 contradicted claims) or `certificate` for `start`, and `evaluation` for `watch`. `"answer"` groups the claims of one answer. `"control": "synthetic"` or `"natural"` marks a claim known to be contradicted; at least 60 are needed and at most 20% of the certificate claims. A line of a judgement file is `{"claim": …, "reviewer": …, "contradicted": …, "passage": …}`, where `claim` is the value from `items.jsonl` and `passage` is a key of `corpus.json` such as `notes.md#3`. A contradicted calibration claim needs its passage.

Everything is stored under `certificates/<name>/` in the data directory. `scores.f32` takes four bytes for each claim and passage. `lumen verify` and `lumen serve` refuse a corpus certificate.

### Sources

`<source>` for `ingest` is read as:

- a git repository when it ends in `.git`, starts with `git@` or `git+`; `#<rev>` checks out a branch, tag or commit. Only remote URLs are cloned: `https://`, `ssh://` or `git@host:path`. A local or `file://` repository is refused, because a clone would run with the local repository's configuration; ingest its working folder instead;
- web pages when it starts with `http://` or `https://`;
- otherwise a local file or folder.

Each document is named by its path relative to the folder that holds the source: `lumen ingest ./corpus/html` names a file `html/git-stash.html`, while `lumen ingest ./corpus/html/git-stash.html` names it `git-stash.html`. Run later ingests from the same source so unchanged documents are recognised; the same file reached through another source is stored as a second document.

Files are read as text, Markdown, code, PDF or Word (`.docx`). Text is decoded as UTF-8, as UTF-16 when it starts with a byte order mark, and otherwise as Windows-1252, which covers Latin-1 files such as older e-books; a file with NUL bytes is skipped as binary. A PDF without a text layer is passed to the command in `LUMEN_OCR_COMMAND` when it is set, with `{input}` and `{output}` replaced by the PDF and a text file to write, for example `ocrmypdf --sidecar {output} {input} -`; without it the file is skipped. Hidden files and folders, and build and dependency folders such as `target` and `node_modules`, are left out; inside a git repository, so are the files that git ignores through `.gitignore` or `.git/info/exclude`. To index an ignored folder, name it as the source. Folders are read one file at a time, so a large folder does not have to fit in memory. Files that are too large or cannot be read are listed under `skipped` in the ingest report instead of being dropped silently.

An interrupted ingest can be run again with the same source: unchanged documents that are already in both indexes are skipped, and the keyword index is committed every 50,000 chunks.

### Time

Two kinds of time are kept apart:

- `--as-of <date>` (and `as_of` on `/v1/query`) is transaction time: documents first seen after the date are dropped, and chunks of text that was edited later are replayed from the revision live at that date.
- A time word in the question is valid time: "as of 2023", "in 2021", "by 2024-03-01", "before 1.70" or "until v2.0". It filters on `valid_from` and `valid_until` from front matter or the ingest flags, so only documents with validity metadata are affected. A release version is dated from changelog-like documents in the collection (a URI containing `changelog`, `releases`, `history` or `news`) with headings such as `## [2.0.0] - 2024-01-01`. The resolved time is reported as `valid_at`. It is not applied when `as_of` is given or `temporal` is false.

### lumen stats

```
lumen stats ltt answers.jsonl --target 0.0099 --delta 0.005 --grid 1,0.95,0.9
```

Learn-then-test over a threshold path, using `lumen-stats`. Each line of the input is `{"sentences": [{"support", "flagged"}]}`. At a threshold, an answer is released when one of its sentences has support at or above it, and it is an error when a released sentence is flagged. The grid must hold at least two points in `[0, 1]`, strictly decreasing; each is tested in order with a one-sided binomial test at `--target` and level `--delta`, and the walk stops at the first point that fails. A point that releases no answer is skipped and left out of the steps. The JSON output lists every tested step (released, errors, upper bound, passed) and `chosen`, the last point that passed, or `null`. Exit codes: 0 done, 2 input error.

## lumen-lab

Run from `python/` with `uv run lumen-lab <command>`. Every command has `--help`. Commands that talk to a server use `--url` before the command (default `http://127.0.0.1:7700`) and send the key in `LUMEN_KEY` when it is set, for example `LUMEN_KEY=lmn_… uv run lumen-lab --url http://127.0.0.1:7700 testset --collection docs --name first`.

| Command | What it does |
| --- | --- |
| `score-external <results.jsonl> --bundle <set.json>` | Score another system's retrieval against span-anchored gold. `--budget` (tokens), `--baseline <results.jsonl>` for a paired comparison, `--rows <file>` for per-question scores. See [Scoring retrieval](evaluation.md). |
| `export-eval-set` | Write an eval set with its documents to one portable JSON bundle. |
| `testset` | Generate an eval set with gold spans: with an LLM when `--provider` is given, otherwise a labelled template fallback. |
| `audit-unanswerable` | Ask an LLM whether the closest passages anywhere in the corpus answer each question labelled unanswerable, and write the verdicts to `benchmarks/labels/unanswerable-audit.jsonl`. Rows with a `reviewed` marker are kept as they are; `--splits` (default `test`) picks the questions. |
| `stage1` | Retrieval metrics for every ready index and mode, uploaded as an experiment and written to `benchmarks/results/<name>.md`. |
| `stage2` | Answer test questions with a provider and judge them (resumable, cached). `--limit 0` only judges answers already recorded; `--rejudge` judges them all again. |
| `stage2-report` | Coverage, correct share and wrong-answer rate of `stage2` runs with 95% Wilson intervals, paired against a baseline run with McNemar's test. `--audit <file>` adds a table without questions labelled unanswerable that the corpus answers (`benchmarks/labels/unanswerable-audit.jsonl`). `--judge-audit <file>` replaces judge verdicts with reviewed ones by run and case (`benchmarks/labels/judge-audit.jsonl`). |
| `audit-sheets` | Blind sheets for two human reviewers of every answer `stage2` runs showed on the test split: question, reference and gold evidence, answer and its cited passages, with no run, version, judge or verifier verdict. Each `--run collection:eval_set:run:version` is matched to its stored traces in `--db`; the two sheets are shuffled with different seeds, five practice items come from dev rows, and the key mapping items to runs goes to a separate `key.json` hashed in `manifest.json`. One access per tier is logged against each `--split eval_set:split` before anything is written; an existing `--out` is refused. |
| `audit-analyse` | Reads both reviewers' label files from `--dir`. Without `--adjudication` it prints raw κ and writes `adjudication.csv` with every disagreement (`label`, `decided_by` of `discussion`, `third` or `stricter`, and `reason` to fill in). With it, writes `benchmarks/results/<name>.md`: wrong of returned, correct of shown and coverage with Wilson intervals, paired M23 vs v1 McNemar with Holm, supported shares, judge and assistant agreement with a confusion matrix, and the partial-as-wrong variant. |
| `gate` | CI quality gate: paired bootstrap of recall against a committed baseline. |
| `calibrate`, `calibrate-answers` | Fit the abstention threshold on retrieval labels or on judged answers. `--risk marginal` (default) uses conformal risk control over all questions; `--risk selective` tests the share of wrong answers among answered questions ([Concepts](concepts.md#two-ways-to-count-risk)). |
| `claims` | Build a claim set labelled by construction for the verifier bake-off. |
| `label` | Label claims by hand in the terminal (resumable). |
| `bakeoff` | Score verifiers against labelled claims: kappa with intervals, and latency. |
| `revisions` | Build the re-anchoring corpus from pinned revisions of the Rust Book, the Rust Reference, rmcp and the Rust release notes: 150 blocks and 150 sentences per pair, each with a stratum and constructed truth where it exists. Writes `spans.jsonl`, `pairs.jsonl` and `manifest.json` to `--out` (default `data/revisions`). |
| `revision-bench` | Score every method (`anchor`, `diff`, `both`, exact match, diff-match-patch) on the `remap` output: false anchors, stale misses, precision and recall with Wilson intervals, McNemar with Holm, and failure examples. `--labels <dir>` adds human truth and the population estimate; without it only constructed strata are reported. Writes `benchmarks/results/<name>.md`. |
| `revision-sheet` | Blind sheet of the pre-registered human sample: the cited text in revision N and every place a method put it in N+1, lettered and shuffled, with no method names. Writes `sheet.md`, `labels.csv`, `labels-r2.csv` for a second reviewer, `key.json` and a hashed `manifest.json`; an existing `--out` is refused. |
| `corpora` | Fetch the pinned benchmark corpora into `data/corpora`. |
| `latency` | Measure per-stage retrieval latency against a running server. |
| `umap` | Project an index to 3D and upload it as a second Observatory layout. |
| `export-replay` | Record collections, traces and projections for the static web demo. |
| `training-data` | Export question and gold-chunk pairs for embedder fine-tuning. |
| `parity` | Compare Lumen's ONNX embeddings with reference vectors. |
| `backend-parity` | Export a backend candidate and compare its token ids and logits with its authors' PyTorch model on synthetic pairs; fails on any mismatch. |
| `backend-export` | Fetch a pinned NLI backend, check its file hashes and export it to ONNX with its `backend.json`; refuses when free RAM is below the model's need. |
| `guards-set`, `guards-check` | Build the typed-guard check sets, then read their test half once and report per-kind fire and hold rates. |
| `swapset`, `swap-t1` | Build the extended constructed swap set from committed corpora, then test T1 on its test half. |
| `bakeoff-sample`, `bakeoff-power`, `bakeoff-report` | Pick the registered bake-off sample from a logged fit read, compute the smallest detectable AUROC gain, then rank backends, bound guard false fires, fit the combiner and apply the default-backend rule. |

## Sharing claims

Nothing is shared unless a reviewer consents to that claim, on the Share screen of the web app or through `PUT /v1/claims/{id}/consent`. These commands work on the local database and write files; none of them sends anything.

| Command | What it does |
| --- | --- |
| `lumen share preview` | Prints the records as they would be packaged, the claims rejected with the reason, the `redactor` version, and an `approval` value for this batch. `--claim ID` selects claims and fails if one may not be shared. |
| `lumen share package --approve VALUE --out FILE` | Writes the signed package. It fails when the batch changed since the preview or the file exists. |
| `lumen share verify FILE` | Checks the signature, prints the contents and says whether this deployment's key signed it. |
| `lumen share withdraw --claim ID` | Withdraws every consent for a claim. `--record ID` does it for a packaged record whose claim was deleted. |
| `lumen share withdrawals --out FILE` | Writes a signed withdrawal request for the withdrawn records. |
| `lumen share status` | Lists what was packaged, the blocked collections, the registered evaluation files and the models or systems whose text claims carry, with whether each is allowed. |
| `lumen share allow-generator KEY` / `disallow-generator KEY` | Confirms that text from this model or system may be used for training. Without it such claims are blocked. `openai` covers `openai/gpt-x`; `external` covers `external:api`. Whether a model's terms allow training is for you to decide. |
| `lumen share eval-set add FILE` / `remove FILE` / `list` | Registers a JSON, JSONL or text file of evaluation items. The Share screen and packaging both reject claims that match it. A registered file that cannot be read stops both. |
| `lumen share block NAME` / `unblock NAME` | Keeps a collection out of every package, for data under terms that forbid training. |

A package is rejected for a claim without consent from every reviewer whose label counts, for one that names Decido-1, for one that matches an evaluation set of this deployment, for one in a blocked collection, for one whose text came from a model you have not allowed, and for one already in a package. These checks are local and do not replace reading the preview: redaction uses patterns and the words around a value to hide contact details, account and document numbers, dates of birth, secrets, and names and addresses that follow a title or a label such as `Name:`. A longer value that is found once is normally hidden wherever it repeats in the claim and its evidence. It can still miss personal data, above all a name with no title or label. The Share screen shows which redactor made the preview and warns when it used rules only. Consent holds for that redactor version: after a change to it, each claim needs a new preview and a new consent. The signing key is `share.key` in the data directory; keep it, because a withdrawal must be signed with the key that signed the package.

### Learned redaction

A token tagger can be added to the patterns. Lumen ships and downloads none, so this needs a folder you exported yourself with `python/lumen_lab/pii/export_tagger.py`, holding `model.onnx`, `tokenizer.json`, `config.json` and `SHA256SUMS`. Set `LUMEN_TAGGER` to `onnx:<folder>`, or place the folder in `taggers/` under the models directory and set its name.

The tagger only adds: everything the patterns hide stays hidden, and the names and anchored addresses the model scores at 0.80 or more are hidden too. The `redactor` version becomes `rules-N+tagger@<hash>`, so earlier consents no longer hold. If the tagger cannot load or fails on a text, preview and packaging stop with an error instead of using the patterns alone. No measurement of redaction quality with a tagger in this engine is published, so read the preview as before.

