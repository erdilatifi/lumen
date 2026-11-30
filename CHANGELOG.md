# Changelog

All notable changes are listed here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/).

## Unreleased

### Added

- `lumen-lab reference-audit --beacon` verifies the drand round's BLS signature against the default chain's public key (`py_ecc`), not only that its randomness is the hash of the signature.
- `install.sh` (Linux x86_64, macOS arm64) and `install.ps1` (Windows x86_64) install a released `lumen` after checking it against the release's `SHA256SUMS.txt`; `LUMEN_VERSION` and `LUMEN_INSTALL_DIR` choose the tag and folder.
- `lumen-verify` platform wheels for Linux x86_64 (`manylinux_2_35`), macOS arm64 and Windows x86_64 carry the `lumen` binary, its ONNX runtime and its configs; `python -m lumen_verify` runs the bundled binary. Each wheel is smoke-tested on Python 3.11 before release.
- The release workflow builds and checks every artifact against `deploy/release/expected-files.txt`, publishes the container image to GHCR (`image.yml`) and uploads to PyPI by trusted publishing with no stored token. Run by hand it is a dry run that never publishes and records time to the first verified answer from a clean container (`benchmarks/t7/measure.sh`).
- CI builds and tests on Linux, macOS and Windows, runs `cargo audit` and `cargo deny`, and tests `lumen-verify` on Python 3.11 and 3.13.
- Book pages: installing and releases, and a licence table for every downloadable model (checked against the registry by a test).

- `lumen evidence record` writes `lumen-evidence/0.1` records: one JSON object per verified answer, with its sources, its claims and, for each piece of evidence, a W3C `TextQuoteSelector` and `TextPositionSelector` (source-file coordinates when the passage has an offset). `--certificate` refuses records not checked under that certificate. JSON Schemas `schemas/evidence-0.1.json` and `schemas/certificate-1.json` (2020-12) with examples in `schemas/examples/`.
- `lumen evidence check` re-checks every quote in a record file against the files under `--root` with the store's re-anchoring and reports `intact`, `moved`, `changed`, `lost`, `missing` or `unanchored`; exit 1 when anything is stale.
- `lumen-lab evidence-recheck --validate data/revisions` turns each span of the revision corpus into an evidence record, runs `lumen evidence check` on the next revision and scores the verdicts against the constructed ones (`benchmarks/results/m40-evidence-recheck.md`, ledger row 69). A 12-span fixture runs in CI.
- `lumen-lab span-gold check FILE [--root DIR]` validates `lumen-span-gold/0.1` label files (one question per line, with the answering spans as selector pairs) against `schemas/span-gold-0.1.json` and, with `--root`, checks that every quote is at its position in the normalised file (`docs/span-gold.md`).
- `lumen evidence export RECORDS --otlp FILE` writes evidence records as an OTLP/JSON trace (`lumen-otel/0.1`, schema `schemas/otel-0.1.json`) with OpenInference span kinds, one deterministic trace per record; `lumen evidence import FILE` reads it back into identical records and refuses an unknown `lumen.otel.version`. Nothing is sent over the network (`docs/evidence-contract.md#tracing-export`).
- Every JSON Schema in `schemas/` is checked against the 2020-12 metaschema, and every committed example against its schema, in the Python CI job.
- `lumen proxy`: an OpenAI-compatible verifying proxy in front of any chat endpoint. `filter` mode releases only checked sentences; `annotate` mode streams the reply untouched and appends a `lumen` chunk. Every reply carries `X-Lumen-Status`, `X-Lumen-Reason` and a top-level `lumen` object. Evidence comes from tool, system and `<sources>` context by an `--evidence` rule. `--certificate` with `--on-model-mismatch provisional|block` enforces a certificate issued with `--generator`. `proxy token [--rotate]` and `proxy check` manage the client token and dry-run the evidence rule. A verifier error fails open as `unverified` with a warning.
- `lumen mock-llm` takes `--generation-ms`, `--reply-model` and `--reply-file`, and lists received `Authorization` headers at `GET /mock/received`.
- `lumen.toml` settings, `lumen config show` (each value with its source), `lumen init` with presets, and `lumen doctor`.
- `lumen verify --stdio` answers one JSON request per line over pipes with one loaded verifier.
- The `lumen-verify` Python package (`sdk/python`): `check(answer, passages)` over a `verify --stdio` sidecar that is started once, restarted once if it dies, and raises typed errors. Timings in `benchmarks/python-sdk/results.md`.
- A GitHub Action (`action.yml`) that installs a released `lumen`, checks its SHA-256 against the release sums or a pinned `sha256`, runs `lumen verify` with `--fail-on` and writes a step summary.
- `examples/` with four runnable examples (CLI verify, Python check, proxy with the OpenAI client, the Action), run by a CI job.
- Book pages: four quickstarts, LangChain through the proxy, and TLS with Caddy (`deploy/tls/`).
- Certificate monitoring: `lumen certify monitor init --label-rate` and `certify monitor add` keep a sampled label stream in `monitor.json`, watched by a fixed-bet e-process with the certificate's θ₀ = α(1 − m_u) and an exactly calibrated alarm level (false alarms ≤ δ for life). `certify status` reports `unmonitored`, `healthy` or `alarm`; `verify` and `serve` take `--monitor` and `--on-alarm abstain|exact|annotate` (default abstain, with a notice); reports carry `certificate.monitor`; `/metrics` exports `lumen_monitor_*` gauges. `lumen-stats` gains `Design`, `FixedBet`, `first_passage` and `lifetime_false_alarm`.
- `lumen certify sample|build|issue|status`: uniform sampling of answers from a collection's traces or a `--record` log, blind items with synthetic and natural controls at a randomised share capped at 20%, union-of-two labelling with flags final, and a `certificate.json` bound to the verifier, backend, calibration and settings hashes. It records the estimated reviewer miss rate m_u and its assumption. A run that cannot certify says which α would be certifiable.
- `lumen verify --certificate <file>` and `lumen serve --certificate <file>` enforce a certificate: reports carry a `certificate` field, `verified_text` keeps only sentences at the certified threshold, a mismatch is exit 5 or a refused start, and a request for another assurance preset is `409 verify/certificate-stale`.
- `lumen serve --certify <run-dir>` mounts a run for the keyboard-first blind labelling screen at `/certify` (`GET /v1/certify/items`, `PUT /v1/certify/labels/{reviewer}`); `--record <file>` appends every `/v1/verify` request and report to a local `lumen-record/1` log.
- `high` assurance (`options.assurance: "high"`, `lumen verify --assurance high`): sentences scored inside the `verify.cascade` band are judged again by `nli-deberta-v3-small`, loaded lazily once. A memory guard refuses a backend that does not fit (`503 verify/does-not-fit`, CLI exit 4); a missing one is `503 verify/backend-unavailable` (exit 3). Reports add `verifier.escalation` and `sentences[].backend`.
- `lumen stats ltt` runs Learn-then-Test over a threshold grid with fixed-sequence testing and Clopper-Pearson bounds.
- Every answer has a `status`: `verified`, `provisional`, `abstained` or `failed`. It is carried by the `done` event, the `lumen` object of the OpenAI endpoint, the MCP structured content and stored traces (migration `0007_answer_status.sql`).
- The web app shows a stream that stopped before its end as incomplete, with a Retry control.
- `lumen verify` checks answers against passages given with them, with no collection and no network: JSON, JSONL, Ragas and DeepEval rows, or `--answer` with `--passage`; `--map`, `--fail-on` and limit flags; exit codes 0, 1, 2 and 3.
- `POST /v1/verify` returns the same `lumen-verify/0.1` report. It needs an API key unless `LUMEN_VERIFY_OPEN=1`, never falls back to another model, and runs at most two checks at once.
- The `lumen-verify` crate holds the claim checker and the request and report types, with no network dependency.
- A fifth verdict, `uncertain`, with reason codes, for standalone checks; the margin is fitted by `lumen-lab margin` on dev claims.
- `lumen-lab verify-input` writes the baseline input from labelled claims.
- `lumen-lab reference-*` imports RAGTruth QA as external human-labelled reference data, pinned by URL, size and SHA-256, with its licence and published agreement recorded. It sizes fit, calibration and lock splits by the floor rule, splits by question group with a salt drawn from a committed secret and a drand beacon round, freezes them in `benchmarks/reference/ragtruth-qa.json`, and logs every read in a hash-chained access log.
- `reference-audit` checks the log chain, the split's provenance and the read rules; `--no-heldout` fails on any calibration or lock read. CI runs the audit without it, because the preregistered held-out reads are in the log.
- `reference-baseline` scores `lumen verify` reports on the fit split: answer and sentence AUROC, risk-coverage, the verdict operating point with a Clopper-Pearson bound on primary responses, length and model controls, and cluster-bootstrap intervals.
- `--assurance exact` on `lumen verify` and `options.assurance: "exact"` on `POST /v1/verify` release a sentence only when it appears word for word in a passage and no context rule (partial quote, entity, attribution, condition, negation, scope, repeated) fires. No model runs. New reasons `not_verbatim` and `context_*`; the report carries `verifier.assurance`.
- `lumen-lab exact-recheck` re-derives exact reports in pure Python and lists every difference; `lumen-lab exact-measure` runs the pre-registered T10 analysis and the coverage on the fit split.
- Typed guards for six kinds of mismatch between a claim and its evidence: number, unit, date, version, identifier and name. Only the number guard ships on, after it passed its pre-registered check set; the others are built and tested but fire only in `lumen lab guards`. A fired guard marks the sentence `contradicted` with its `*_mismatch` reason. Quoted sentences skip the guards.
- `--backend <name>` on `lumen verify`, `lumen serve` and `lumen lab verify-bench` picks the NLI backend; each backend directory carries a `backend.json` with its thresholds and margin. `--verifier` is an alias.
- `lumen-lab backend-export` exports candidate backends to ONNX behind a RAM gate, with pinned upstream revisions and file hashes and a contamination record read from each model card.
- `lumen-lab guards-set` and `guards-check` build the typed-guard check sets and read their test half once; `swapset` and `swap-t1` build the extended swap set and test T1 on its test half.
- `lumen-lab bakeoff-sample`, `bakeoff-power` and `bakeoff-report` run the pre-registered backend bake-off on a registered sample of the RAGTruth QA fit split: AUROC and AURC with cluster-bootstrap intervals, typed-guard false fires, a monotone combiner (exploratory) and the default-backend rule.
- The `lumen-stats` crate holds the statistics behind risk-controlled release, in pure Rust with `thiserror` as its only dependency: Clopper-Pearson bounds and required sample sizes, a two-tier reviewer miss bound from hidden controls, fixed-sequence Learn-then-Test, the grounding certificate with its δ split and sensitivity table, per-stratum certificates, a prediction-powered mean estimate, a betting confidence sequence and a drift e-process. Values match SciPy and published examples to 1e-9.
- `cargo run --release -p lumen-stats --example coverage` runs the whole-certificate coverage simulation and writes `benchmarks/stats-coverage/`.
- `python/tests/test_stats_parity.py` keeps the lab's Clopper-Pearson bounds in step with the crate's fixtures.

### Changed

- Every surface shows one final text decided by the status: the verified answer, the abstain notice, or a provisional answer prefixed with "Unverified draft: unsupported sentences are not removed." A failed answer is an error everywhere.
- **Breaking:** OpenAI streaming clients receive the final text in one chunk once checking is done, not token by token. Keep-alive comments are sent while the answer is checked.
- **Breaking:** a failed OpenAI stream ends without `[DONE]`.
- **Breaking:** `lumen ask` prints only the final text on stdout, and stderr shows progress, never the draft. It exits 2 when it abstains and 1 on an error; both used to exit 0. `--json` keeps its shape, apart from the new `status` field.
- **Breaking:** a provider stream that ends without `[DONE]`, or stops at the token limit, is an error, not an answer.
- The MCP text of a provisional answer starts with the provisional prefix.
- Provenance export: `prov:value` is the shown text, not the draft.
- Promote-to-eval refuses failed traces.
- The lab graders score the shown text, and failed runs leave the answered set. Earlier results were graded on the full draft; their result files say so.
- The audit sheet commands refuse to overwrite a sheet that already holds labels.
- Web `AskState.status` gains `incomplete`.
- A sentence decided clause by clause now scores its weakest clause and takes its evidence from the clauses. A numbered claim held by its clauses stays supported, and engine verdicts for such sentences can change.
- NLI pairs from every sentence of an answer are scored in one batched pass.
- `ClaimCheck` gains `clause_decided`. `lumen lab verify-bench` rows gain `status` and `contradicted`.
- The GitHub Action's step summary is built with `sed` and `awk`; it no longer needs `jq`.
- `lumen collection list` and `lumen index list` with nothing to list say on stderr how to index a first collection. `lumen pull --help` names the verifier and embedder ids.

### Unchanged

- `nli-deberta-v3-xsmall` stays the default NLI backend: in the bake-off the gain of `nli-deberta-v3-small` was not above zero (`benchmarks/bakeoff-v2/report.md`).
- The native `/v1/query` stream still sends draft tokens as they are generated, followed by `done`.

### Compatibility

- A Rust client that deserializes `Done` with `deny_unknown_fields` would reject the new `status` field. No such client exists in this repository.
- Traces stored before migration 0007 get their status derived from the stored `abstained` flag when replayed.
