# Open items

Everything in the research plan (`docs/research/research-atlas.md` §7) that is built but not finished, measured or wired up. An item leaves this list only when its code path is complete, tested and measured, or when it is removed. Owner-only chores (accounts, labelling sessions, Docker) live in `docs/HUMAN-TASKS.md`; this file links to them where they block code.

Status as of 2026-11-19 (M21). The owner items of Phases 2 to 14 (M31 to M43) are listed as of 2026-11-30 (M43). Swept in M53 (2026-12-07): every row below is done or names its blocker.

## Phase A: measurement foundation

| # | Item | State | Blocked by | Done when |
| --- | --- | --- | --- | --- |
| 1 | Paired tests, BH, MDE, Brier and log loss | done | — | — |
| 2 | Three-tier split | done; oversized groups go to dev and scarce groups are shared between confirm and sealed (M12); rmcp uses g4 (M21) | — | — |
| 2 | rmcp held-out tiers are small | done (M21), limit accepted: 149 model-written questions on documents outside the dominant group give split g4 with 199 dev, 99 confirm and 117 sealed answerable questions (was 33 and 34 held out). The power-analysis size is 283 per held-out tier; about 584 unused facts remain against about 678 needed, so the corpus cannot reach it and the smaller tiers are accepted | — | — |
| 3 | Hand labels for 150–200 dev questions, 20% double-labelled, PPI estimates | picker and κ code exist; no human labels | owner labelling (`HUMAN-TASKS.md`, "Label 100 claims") | `labels.py` has ≥150 human rows, κ and PPI intervals reported in a devlog |
| 4 | Reproducibility record, refusal on extra factors | done | — | — |
| 5 | Queue times, Criterion per stage, open-loop load | done; load at 1/2/4 rps all OK, queue p95 ≈10 ms at 4 rps (M12); the knee is between 4 and 8 rps on the 5.8 GB laptop, where the verifier queue p95 reaches 4.9 s at 4 rps and 503 shedding starts at 8 rps (M20) | — | — |
| — | Confirm-tier rerun of the M8 relevance gate | not run | a candidate that wins on dev | a dev winner is read once on confirm and logged in `benchmarks/splits/*.reads.jsonl` |

## Phase B: answer what was asked

| # | Item | State | Blocked by | Done when |
| --- | --- | --- | --- | --- |
| 6 | Question classifier | done | — | — |
| 6 | Calibration per question class | done (M21): `trust` and `slot-report` print ECE and Brier per class; classes under 15 answered questions are pooled. On rust dev (`m16-b`) ECE is 0.445 factoid, 0.385 other, 0.534 procedural, 0.556 pooled comparison and multi-part, 0.467 overall (`benchmarks/results/m21-class-calibration.md`) | — | — |
| 7 | Typed-slot check | built, measured: 14/86 flagged, 6 correct answers lost, 8 wrong or unanswerable caught (`benchmarks/results/m11-slot-report.md`); the `--slots` arm loses answers significantly | — | stays opt-in; revisit only with human labels |
| 8 | SQuAD-2 reader (null margin, answer span) | done (M16): every quality metric unchanged on four dev sets, +1.27–1.39 s per question and ≈0.7 GB; stays opt-in | — | — |
| 8 | Fit of `w_reader` | done (M16): 0.101 on rust, 0.008 on rmcp, held-out log loss and Brier gains inside the intervals; shipped weight stays 0, so nothing to hold on confirm | — | — |
| 9 | Evidence Completeness Planning (`--complete`) | built, measured (arm D): no significant gain with the mock generator | refusing generator | arm D rerun with a generator that can refuse |
| 10 | Staged verifier (`--staged`) | built, measured (arm C = arm A with the mock) | refusing generator | arm C rerun with a generator that contradicts |
| 10 | Verifier error correlation | command exists | human labels (item 3) | `error-correlation` run on labelled rows |
| 11 | Five-arm ablation A–E | run on g1 dev (M11): no winner after BH | refusing generator for the full picture | arms rerun with a hosted model the owner approves |
| 12 | Code-symbol graph | built; stubs resolve inside impls of their trait, imports inside their module (M12); on rmcp g3 dev: citing gold +0.5 pt (n.s.), engine +33 ms (significant); stays opt-in | — | — |
| 12 | Symbols with a real generator | not measured; the mock only paraphrases, so longer evidence cannot change correctness | refusing or judged generator (same as item 11) | `--symbols` arm rerun with a judged generator on rmcp g3 dev |
| 12 | Import rule on `#[path]` and renamed re-exports | done (M19): an import whose module is declared with `#[path]` reads the mapped file; a name bound by `pub use … as` is retried under its original name; both occur in rmcp (a `#[path]` test module and an alias of an external crate type) | — | — |
| — | Stray rmcp index `01a1e533c3ad76f4b9e43ef2e3c47cb2` | left in `.lumen`; `lumen index rm <id>` can now delete it (M19) | owner decides to delete (destructive) | deleted or kept on purpose |

## Phase C: trust that can be stated

| # | Item | State | Blocked by | Done when |
| --- | --- | --- | --- | --- |
| 13 | Partial answers (`--partial`, `verify.partial`) | built, tested, measured (M13): on rust g1, rmcp g3 and out-of-scope dev, every quality metric changes by exactly zero; the mock writes almost no unsupported sentences; stays off by default | refusing or judged generator (same as item 11) | `--partial` arm rerun with a generator that writes unsupported sentences |
| 14 | Risk Contract (`risk-contract`, `contract-check`) | built and tested; fitted on m11-b rust and m12-b rmcp dev: no threshold certifies 10% (tightest bounds 65.9% and 52.0%), confidence does not separate right from wrong above the deployed threshold (M13) | a generator whose answers are mostly right, and human labels (item 3) to trust the judge | a contract certifies a stated target on dev and holds on confirm |
| 14 | Contract below the deployed threshold | grid starts at the deployed threshold, because rows under it were never answered | missing data: the evaluation indexes and eval sets exist only in the build machine's `.lumen`, built with the embedder M49 replaced; they have to be rebuilt on the new default before the run | the grid covers thresholds under the deployed one |
| 14 | Contract in the API and UI | done (M14): `Calibration.contract`, refused when a certified contract does not govern the threshold, Lab screen prints the guarantee; both M13 contracts published | — | — |

| 15 | Evidence Mutation Testing with sham controls (`lumen-lab mutate`, `evidence` edits on `/v1/query`) | built, tested, measured (M14): delete, number and negate react 98–100% against 0–14% for shams on rust g1 and rmcp g3 dev; repair (adding gold) reacts 0–2%; the mock copies evidence, so this is sensitivity, not faithfulness | refusing or judged generator (same as item 11) | `mutate` rerun with a generator whose faithfulness is in question; sham rate stays at its floor |
| 16 | Injection and hidden-text defences, attack suite (`lumen-lab attack`) | done (M14): invisible characters and hidden HTML stripped at ingest, instruction sentences flagged and optionally scrubbed (`scrub`); instruction and hidden attacks 0% with scrub, 0% clean flags, no clean accuracy cost; plain false statements pass | — | — |
| 16 | Hidden text in PDFs (white or zero-size glyphs) and image alt text | done (M19): white, invisible-mode and sub-point glyphs are dropped from PDF pages and form streams; HTML alt text and Word image descriptions are indexed as `[image: …]` and screened; hidden Word runs are dropped | — | — |
| 16 | Permission-aware retrieval (ACLs) | done (M21): keys carry groups and collections list the groups that may read them (empty = open). Collection lists, retrieve, query, OpenAI routes, MCP tools and collection records filter by the caller's groups; a hidden collection answers the same 404 as a missing one; existing keys get `*` (migration 0006); API tests cover each route | — | — |
| 15 | Repair operator | an added gold span almost never changes the answer; it is appended after the retrieved sources | refusing or judged generator | repair rerun with a real generator, or added spans ranked among the sources |
| 16 | Attack suite with a real generator | the mock does not follow instructions, so the suite measures detection and scrubbing, not compliance | refusing or judged generator (same as item 11) | attack success rate measured with and without `scrub` on a real generator |
| 17 | PROV-O provenance record (`/v1/traces/{id}/provenance`) | done (M14) | — | — |
| 18 | Bitemporal validity, `stale`, `--as-of` | done for documents and their current text (M14) | — | — |
| 18 | Replay of earlier revision text | done (M19): replaced chunks are archived per revision (migration 0005) and `as_of` searches the revision live at that time with the same dense and BM25 scoring | — | — |
| 18 | Validity from changelogs and ingest flags, time words in questions | done (M19): `ingest --valid-from/--valid-until` override front matter; years, dates and release versions in a question filter by valid time, releases dated from changelog headings; reported as `valid_at` | — | — |
| 18 | Measurement on a dated corpus | done (M21): 61 dated rmcp releases from its changelog (`lumen-lab temporal`). Temporal on vs off: recall@1 62.3% vs 24.6% on named-release questions and 44.8% vs 5.2% on dated ones, stale@1 down about 40 points; as-of replay of one rewritten page 62 of 62. The run found and fixed not-yet-valid documents crowding the candidate list (`benchmarks/results/m21-temporal.md`) | — | — |
| 19 | Diff-based span remapping, survival rate (`/v1/remap`, `lumen-lab survival`) | done (M14): combined method 96.4–100% correct under six edits on rust g1 and rmcp g3 dev; deletes always stale. Real revisions: M24, constructed strata 0 false anchors in 2,457 after a fix; human strata pending | — | — |
| 20 | Drift by kind wired to `contract-check` (`lumen-lab drift`) | done (M14): both negative controls quiet, the rmcp-on-rust positive control raises the query alarm | — | — |
| 20 | Drift on live traffic | done on replayed traffic (M21): `lumen-lab drift-replay` sends dev questions to a server in Poisson arrival order and runs the charts on its stored traces in arrival order. The negative control raised no alarm; with rmcp questions creeping in, every signal alarmed and the charts first crossed at creep question 56 (12 intruders). `lumen-lab drift-traces` runs the same charts on any server's served answers against a trust run (`benchmarks/results/m21-drift-replay.md`). This is a replay, not live traffic | a deployment with real query traffic | `lumen-lab drift-traces` on real traffic against the trust run used for its calibration |
| — | Correct answers held back by the verifier | window premises, claim splitting and digit separators (M16 §5), then citation gaps, uncited inference and list numbers (M17) with no new false accepts on the labelled benches; stage 2 dev shown-correct 13 → 19 → 24 of 44, none incorrect, held-correct 17 → 12, v4 vs v3 p 0.23; NLI still scores code identifiers and `::` paths low, number words stay demoted, the off-topic gate holds some short correct answers and shown answers log no relevance score to retune it | human labels (item 3) to tell verifier misses from reference errors | held-correct rate falls significantly on dev with no rise in shown-incorrect |

## Phase D: speed, retrieval and ingestion

| # | Item | State | Blocked by | Done when |
| --- | --- | --- | --- | --- |
| 21 | One CPU budget (`LUMEN_CPU_BUDGET`, `LUMEN_ORT_POOL`) and admission control (`LUMEN_LATENCY_BUDGET_MS`, 503 with `Retry-After`) | done (M15): global and session ORT pools within noise of M12 at 1/2/4 rps; shedding checked at a 1 s budget after fixing an idle-server latch | — | — |
| 21 | FP32 decision-disagreement bakeoff (`bakeoff --reference`) | done (M16): int8 xsmall flips 0–2% against its FP32 reference, int8 small 2–13%; int8 xsmall stays default | — | — |
| 22 | Packing objectives (`pack.objective`: rank, mmr, submodular) | done (M15): no objective beats rank on rust g1 or rmcp g3 dev; submodular loses 9–21 pt; rank stays default | — | — |
| 23 | Channel novelty (`lumen-lab novelty`) for BM25 and dense | done (M15): each channel finds gold the other misses (dense 6.6–13.1%, BM25 0–8.9% of gold characters); hybrid stays | — | — |
| 23 | Inference-free sparse and colbert-small MaxSim arms | done (M16): sparse adds 0–0.3% unique gold, ColBERT 0–2.5% (at most 3.5% of questions) on rust g1 and rmcp g3 dev; neither wired in, hybrid stays | — | — |
| 24 | HTML tables with headers, named boilerplate, link-list removal | done in code and tests (M15) | — | — |
| 24 | HTML cleaning measured | done (M21): 55 rust book chapters rendered to HTML with synthetic page chrome, 85 dev questions with gold spans placed in every corpus and confirmed by `reanchor`; recall@10 92.9% Markdown, 95.3% cleaned, 94.1% raw markup, no difference beyond chance; the cleaner cuts chunks from 1934 to 899 (`benchmarks/results/m21-htmlclean.md`) | missing data: no crawled site with heavy boilerplate has gold spans | `lumen-lab htmlclean` on a crawled site with gold spans |
| 24 | Parser-trouble flags and Docling arbitration | dropped (M19): owner declined Docling (torch is too heavy for a 6 GB laptop) | — | — |
| 25 | Rotated int8/int4 codes with a certified exact top-k (`LUMEN_VECTOR_BITS`) | done (M15): int8 rescores 0.6% of rows (3.0 ms), int4 25.7% (13.3 ms) on the 9,029-row rust index; int8 stays default | — | — |
| 26 | AutoLab (`lumen-lab autolab`): successive halving, Pareto front, BH winners | done (M15): no BH winner over eight query-time pipelines on either corpus; confirm tier not read | — | — |
| 26 | Ties at the first rung | done (M19): arms tied with the last survivor are kept together | — | — |
| 26 | Factorial interaction checks | not run: no single factor wins, and dev pools cannot resolve a 2×2 interaction | a factor that wins on its own | a 2×2 run around the winning factor on dev |
| 27 | Global mode routing (community summaries, RAPTOR tree) | not built | owner approves a hosted LLM for ingest | global questions routed and measured against hybrid |
| 28 | Hardware detection and named profiles (`--profile`, `LUMEN_PROFILE`, `GET /v1/system`) | done (M20): `lite` is picked on the 5.8 GB laptop and equals the M15–M18 defaults | — | — |
| 28 | Thread and batch settings of `standard`, `workstation` and `server` | forced `standard` on the 5.8 GB laptop had the same quality, a higher p95 at every load rate, and 235 vs 397 OK at 8 rps (M20); never run on a machine that meets the tiers | a machine of each tier (a GitHub runner has 2 physical cores, below `standard`'s 4) | trust and load on that machine, each tier against `lite`'s split, interleaved |
| 28 | Quality arms for big tiers: reranker on, verifier small or FP32, a reader, FP32 instead of int8 vector codes, a larger embedder | not in any profile; each is unmeasured on big hardware, or measured as no gain (M15, M16) | a machine of each tier, and the latency budget each arm costs there | a paired gain on rust g1 and rmcp g3 dev within the tier's latency budget |
| 28 | ORT session replicas for the verifier | resolved in M53: `LUMEN_VERIFY_REPLICAS`, default 1. On a 4-CPU runner two sessions served 5.88 against 4.38 requests per second at 8 offered and 6.73 against 4.17 at 16, with 220 MB more peak memory; no difference at 4. Evidence: `benchmarks/verify-load/results.md`, [run](https://github.com/erdilatifi/lumen/actions/runs/47793496075) | — | — |
| 28 | Linux and macOS detection on real machines | resolved in M53: `/v1/system` matched `free`, `nproc`, `lscpu` and `sysctl` on Ubuntu and macOS runners, and reported a container's 4 GB limit. Evidence: `platform-detection` in `machine-checks.yml`, [run](https://github.com/erdilatifi/lumen/actions/runs/47798458521) | — | — |
| 28 | GPU execution providers (DirectML, CUDA, CoreML) | detected and reported by `/v1/system`; sessions always use the CPU provider | a GPU machine | a profile that uses a GPU provider, measured against CPU |

## Found in end-to-end testing (M18)

| # | Item | State | Blocked by | Done when |
| --- | --- | --- | --- | --- |
| — | IO error message repeated on `ingest` of a missing path | done (M18): `Error::Io` is transparent, tested by `io_errors_name_their_cause_once` | — | — |
| — | Pareto labels overlap in Lab | done (M18): labels are placed around their point without overlapping a label or a point; ones with no free spot appear on hover | — | — |
| — | Served web app can be stale | done (M18): `lumen serve` prints a STALE line when `web/src` is newer than `web/dist/index.html` | — | — |

## Owner items, Phases 2 to 14 (M31 to M43)

One deduplicated list of the "Owner items" and "Waiting on the owner" sections of M31 to M43. Each row names the one thing that blocks it; the code side of each is done.

| # | Item | Blocker | From |
| --- | --- | --- | --- |
| O5 | List the Action on the GitHub Marketplace. `v0.1.0` was released on 2026-12-06 with binaries for three platforms, wheels, sdist, SBOM, replay demo and checksums (https://github.com/erdilatifi/lumen/releases/tag/v0.1.0) | the Marketplace terms, which only the owner can accept | M39, M41, M48 |
| O10 | Run `deploy/tls/` on a real domain and record it in `docs/book/src/tls.md` | a domain with DNS and open ports 80 and 443 | M39 |
| O12 | Run the LangChain page against a hosted model; regrade the M30 answers with a hosted model | resolved in M55 where the freeze allows, evidence: `benchmarks/results/langchain-hosted-2026-12-07.md` (page run against Groq, `verified`) and `benchmarks/results/answer-quality-shown-regrade.md` (6 dev-tier rows regraded, 5 correct → partial). Left: (1) the weekly `langchain` workflow needs the repository secret `GROQ_API_KEY`, an owner action (GitHub Models, the key-free route, was retired on 2026-07-30); (2) 8 test-split rows outside the dev tier (3 rust, 5 rmcp) are not regraded: evaluation freeze; lifting it is an owner decision, then `lumen-lab regrade-shown --tiers dev confirm sealed --candidate ID --milestone ID` regrades them in one step | M31, M39, M55 |
| O15 | A real certificate and a measured miss rate m_u: run `lumen certify` on the owner's answers and label at `/certify` with hidden controls | two human reviewers | M35, M37, M38 |
| O16 | Human labelling speed (the A4 figure is an AI agent's pace) | a human reviewer | M37 |
| O17 | A real label stream and label rate for the monitor | human reviewers and the owner's deployment | M38 |
| O18 | A second labeller for the margin set, and a larger human-labelled set for `high` (2,640 groups per held-out split; RAGTruth QA has 984) | owner funding labels or naming a second labeller | M31, M32 |
| O19 | Human spot check of the model-built sets: the 40 T10 test ids named in the pre-registration, the guard check sets and the swap set | a human labeller | M33, M34 |
| O20 | Two reviewers judge the 45 released natural sentences as context errors | owner naming two reviewers | M33 |
| O22 | Label the T2 (111) and T3 (678) strata of the revision corpus | human labellers | M40 |
| O23 | Near-duplicate questions across groups | resolved in M55 for the fit split, evidence: `benchmarks/results/ragtruth-near-duplicates-fit.md` (0 of 70 candidate question pairs judged the same; no near-copied passage across groups). Left: fit against calibration and lock: evaluation freeze; lifting it is an owner decision, then export each split with `reference-export` (a logged read) and run `lumen-lab near-duplicates --exports <fit> <calibration> <lock>` | M32, M55 |
| O25 | Independent check of the pre-freeze base-rate disclosure | independent review | M32 |
| O36 | Timing-only rerun of the three `run.ps1` runs for the T5 latency ratio | the evaluation freeze: the three runs score the calibration split, and a timing rerun reads it again; needs the owner's approval of that read and an idle machine holding the request files | M36, M37, M38 |
| O41 | Name maintainers in `GOVERNANCE.md` beyond the owner | owner decision | M42 |
| O42 | Review and post the launch drafts in `docs/launch/` | owner accounts and judgement | M42 |
| O46 | Whether a real LLM obeys unscrubbed injected instructions (INJ-1) | owner approval for a paid hosted-LLM run; a local LLM is excluded on this machine | M46 |
| O47 | Blind human validation of the synthetic gold spans behind claims 1, 2 and 12: label the 150 sheets in `benchmarks/audit/2026-11-20-span-validation/`; until then the Lab screen says the check is pending | owner naming two reviewers | M48 |
| O51 | Measure the LLM judge (`backends/<name>/judge.json`) on the LLM-AggreFact dev split: accuracy, latency and cost per claim, beside the ONNX default | a `JUDGE_API_KEY` repository secret and the owner's choice of endpoint and model; the `aggrefact` workflow then scores it as `lumen@<ref>+judge` | M57 |

Dropped from the devlog lists:

- Wiring `lumen-stats` into the server (M35): resolved in Phase 8 (M37), where `lumen-server` serves the certification workflow and `crates/lumen-server/tests/api.rs` covers it.
- The Phase 8 lock read (M36): resolved in Phase 8 (M37), the preregistered reference run.
- The locked release binary and the protected processes (M36, M37, M38): a note about this machine, not work; it blocked O11 until the processes were gone on 2026-12-06 (M46).
- O14, `reference-audit --no-heldout` in CI: resolved in M44 (f769ef2). The Phase 3 spec already drops the flag once calibration may be read; CI now audits the preregistered reads, and `test_ci_reference_audit_passes_on_the_committed_log` checks it.
- O2, the name check: decided in M44 under the owner's approval of every step that costs no money. On 2026-11-30 `lumen-verify` returned 404 on both PyPI and crates.io, so the name is free and stays.
- O21, after the missed T10: decided in M44 under the owner's approval of every step that costs no money. T10 stays reported as missed; no revised rule is adopted without a new pre-registration and a fresh test set.
- O27, the drand BLS signature: resolved in M44 (b6c0188). `py_ecc` passed a SkillSpector review (every HIGH finding was in CI scripts, Makefiles or hex test vectors, none in the package), and `reference-audit --beacon` verifies the round's signature against the default chain's public key; it passes on the committed manifest.
- O29, HHEM: decided in M44 under the owner's approval of every step that costs no money. HHEM is not scored, because no human-labelled set without RAGTruth overlap is available; M34 discloses the reason.
- O30, `small` versus `xsmall`: decided in M44 under the owner's approval of every step that costs no money. `xsmall` stays, and the limit that the fit sample detects only gains of 0.075 or more stays disclosed; no lock read is spent on it.
- O31, the 46 malformed swap-set controls: decided in M44 under the owner's approval of every step that costs no money. The frozen set stays unchanged, as M34 discloses; changing it would need a new registration.
- O32, the bake-off results: decided in M44 under the owner's approval of every step that costs no money. They are published with the repository in `benchmarks/bakeoff-v2/` and ADR 0012.
- O4, the release dry run and T7: resolved in M45. Dry run 46649694785 on 353c25a passed every job with publish and PyPI skipped (https://github.com/erdilatifi/lumen/actions/runs/46649694785); T7 is claim 70 in the claims ledger, labelled as a GitHub runner.
- O7, `cargo audit` and `cargo deny`: resolved in M45. Both jobs passed with no finding in CI run 46614321489 on 73bd2e6 (https://github.com/erdilatifi/lumen/actions/runs/46614321489).
- O8, the quickstarts on macOS and Windows: resolved in M45. The `cross-os` job ran all five quickstart scripts on Ubuntu, macOS and Windows and passed in CI run 46614321489 on 73bd2e6.
- O33, the optional 10-hour fit rerun: decided in M44 under the owner's approval of every step that costs no money. It is declined; the M32 results stand with their recorded build.
- O35, the cascade band: decided in M44 under the owner's approval of every step that costs no money. `configs/pipelines/default.yaml` keeps `verify.cascade` unset, so a `high` request does not load `nli-deberta-v3-small` (about 1 GB peak) on the lite profile; a pipeline can still set the band.
- O43, the book on GitHub Pages: resolved in M48. Pages was never enabled while the repository was private; after it was made public on 2026-12-06, Pages was enabled with Actions as the source and docs run 47669117735 deployed the book and the replay demo (https://erdilatifi.github.io/lumen/, https://erdilatifi.github.io/lumen/demo/).
- O6, the public GHCR image: resolved in M48. The package took the repository's public visibility on 2026-12-06; an anonymous registry token pulls the manifests of `ghcr.io/erdilatifi/lumen:latest` and `:v0.1.0` (HTTP 200).
- O3, `lumen-verify` on PyPI: resolved in M48. After the owner added the publisher for `pypi.yml`, run 47677148402 published 0.1.0 with the three platform wheels and the sdist (https://pypi.org/project/lumen-verify/0.1.0/); `pip install lumen-verify==0.1.0` in a fresh environment installed the bundled binary and `check(...)` returned `supported`.
- O39, the DCO text: resolved in M48. The sign-off rule and the certificate moved into a "Sign-off" section of `CONTRIBUTING.md`, which also gained the three crates and the Python SDK its layout table lacked; `docs/contributing/dco.md` was removed and `GOVERNANCE.md`, the README and the pull-request template link the new section.
- O1, commercial use of the defaults: fixed in M49. `default.yaml` and `commercial.yaml` load `granite-embedding-small-english-r2` and `granite-reranker-english-r2` (Apache-2.0, trained without MS MARCO) with `relevance_min` 0.825; on every dev set neither changes answered-correct or shown-incorrect significantly, at 57 to 108 ms more engine time and 133 to 162 MB more peak RAM (`docs/adr/0019-commercial-default-models.md`, `benchmarks/results/m49-*.md`). The earlier default is kept as `m48-default.yaml` for research use. The confirm-tier read (O49) and the pretraining-corpus question (O48) were closed in M56.
- O40, a DCO check: resolved in M48. `.github/workflows/dco.yml` fails a pull request when a non-merge commit not made by a bot lacks a `Signed-off-by` line matching its author; it applies from the first pull request after it landed, so earlier commits need no rewrite. `test_the_dco_check_needs_a_matching_sign_off_on_each_human_commit` runs its script on sample commits.
- O44, tenants, SSO and quotas: decided in M48. They stay non-goals, as PLAN v2 lists them, and belong to a later plan; `docs/audit/ENTERPRISE_READINESS.md` records the decision.
- O45, encryption at rest: decided in M48. Volume encryption, as the security guide describes; SQLCipher is not adopted.
- O9, the Docker image with the `LUMEN_HOST` default: resolved in M48. The `image` job of release run 47679109768 (v0.1.1, 52a2c60) built the image, ran it with port 7700 published and no `LUMEN_HOST`, and `/health` answered `{"status":"ok"}` through the published port (https://github.com/erdilatifi/lumen/actions/runs/47679109768).
- O37, the live `assurance: high` check: resolved in M48 on a GitHub runner with 16 GB, since this machine never holds 1.1 GB free. `machine-checks.yml` run 47683129099 served the default pipeline with the cascade band set; the in-band request returned HTTP 200, `assurance` `high`, `escalated` 2 and the `nli-deberta-v3-small` `backend_sha256` (https://github.com/erdilatifi/lumen/actions/runs/47683129099).
- O38, `Design` on another machine: resolved in M48. `the_certified_design_is_bit_stable` pins λ, the threshold, the false-alarm bound and the power to their bits and the window to 93; it passed on Ubuntu, macOS and Windows in the `cross-os` jobs of CI run 47682014537 (https://github.com/erdilatifi/lumen/actions/runs/47682014537).
- O34, the PPI++ and betting fixtures: resolved in M48 on a GitHub runner, since `confseq` never installed here. The `stats-fixtures` job of `machine-checks.yml` installs `ppi-python` 0.2.3 and `confseq` from commit c08c6a6 (both passed a SkillSpector review: every HIGH finding was in example notebooks' PNG output, a dataset downloader the fixtures never call, or confseq's vendored googletest) and regenerates both fixtures with `generate.py`. Run 47697182919 showed the packages agree with the earlier formula-based fixtures within 1.1e-16 and 2.0e-13, so the package values were committed; run 47697448900 regenerated them byte for byte (https://github.com/erdilatifi/lumen/actions/runs/47697448900).
- O28, the four refused backend exports and `mdeberta`: resolved in M48 on a GitHub runner with 16 GB. The `backend-exports` job of `machine-checks.yml` exported minicheck-roberta-large, minicheck-deberta-v3-large, factcg-deberta-v3-large and hhem-2.1-open, loaded each in `lumen verify`, and scored `mdeberta-v3-base-xnli` on the registered bake-off sample, rebuilt from a logged fit read: sentence AUROC 0.719 [0.670, 0.774], reported only (claim 37, `benchmarks/bakeoff-v2/mdeberta/`). The first attempts found four bugs that the RAM gate had hidden, and each is fixed and tested: missing `onnxscript`, HHEM's tied T5 embedding, HHEM's export through the dynamo exporter, and the entailment label lookup in `lumen-models`. Run 47701933089 (https://github.com/erdilatifi/lumen/actions/runs/47701933089).
- O11, release-build timings: resolved in M53 on a GitHub runner. `benchmarks/proxy-latency/results.md` and `benchmarks/python-sdk/results.md` are the release-build runs, and claims 66 to 68 carry the new numbers ([run](https://github.com/erdilatifi/lumen/actions/runs/47793496075)).
- O24, the time anchor and the uncommitted log tail: resolved in M53, with its limit. The first record of the freeze commit `5466de4` held outside this machine is GitHub's CI run 46543113899 of its descendant `3d5af84`, created 2026-12-01T00:11:28Z (https://github.com/erdilatifi/lumen/actions/runs/46543113899); earlier times stay self-reported and no later step can change that. `reference-export` now refuses to read while the access log has uncommitted lines, so at most the latest read is uncommitted (`python/tests/test_reference_log_guard.py`).
- O26, the training data of `nli-deberta-v3-xsmall`: resolved in M53 from the upstream records. Its model card names SNLI and MultiNLI only (https://huggingface.co/cross-encoder/nli-deberta-v3-xsmall), on `deberta-v3-xsmall`, pretrained on Wikipedia, BookCorpus, CC-News, Stories and OpenWebText (appendix A.2 of https://arxiv.org/abs/2111.09543). Neither record names MS MARCO or RAGTruth. Whether web crawls in pretraining contain the same pages as RAGTruth's source texts is not recorded upstream.
- O13, a live collector for the exported trace: resolved in M48 with Jaeger 1.76.0 (`jaegertracing/all-in-one`, pinned by digest) as a service container on a GitHub runner. The `trace-collector` job of `machine-checks.yml` verified one answer with `lumen verify --backend lexical`, built its record with `lumen evidence record`, wrote it with `lumen evidence export --otlp`, and posted the file unchanged to Jaeger's OTLP/HTTP `/v1/traces`. Jaeger's query API listed the `lumen` service, returned trace 954436d5da9d281888f656a1c600c826 with the four exported spans (`lumen.verify`, `lumen.sources`, two `lumen.claim`) under their exported ids and parent links, and found it in a search by service. Phoenix and Langfuse were not run. Run 47800040999 (https://github.com/erdilatifi/lumen/actions/runs/47800040999).

## Grounding plan, stages 4 to 9 (2026-12-08)

| # | Item | State | Blocked by | Done when |
| --- | --- | --- | --- | --- |
| G1 | Date, version, identifier and entity guards | built, off: below the 80% lower bound (`benchmarks/results/guards-check-s4.md`) | parse recall; the test half has been read twice, so a third reading needs new items | a kind passes on items it was not fitted on |
| G2 | Stage 5 combiner in the product | measured in the harness, not shipped (ADR 0020) | a run-time `novel_mass` and a per-sentence measurement | the three steps of ADR 0020 pass |
| G3 | Unsupported side of certified abstention | never certifies on AggreFact (stage 6) | no signal reaches 95% on that side | a side threshold passes its bound |
| G4 | Cascade of the abstain band to a judge (stage 7) | built, not measured | no `JUDGE_API_KEY` repository secret; the owner picks and pays for the judge | one dev run and its `cascade.py` report |
| G5 | Training on clean multi-hop data (stage 8) | both data builds failed the 1-in-200 label check, and the program build failed a looser 2% check on a fresh sample (6 of 200 wrong, mostly deletion negatives), so no model was trained (`docs/prereg/2026-12-09-grounding-s8-label-gate.md`) | a new variant needs its own pre-registration and an owner decision; human labels of the training items would also replace the self-check |  a model is measured against the keep rule, or stage 8 is closed |
| G6 | Lumen-Ground (stage 9) | definition, tooling and 128 seed items from the Rust Book (`benchmarks/labels/ground/`) | two annotators, and answers from two more corpora | 500 items double-labelled and adjudicated |

## Rule for new work

A feature merged behind a flag is listed here until its arm has been measured. A command that exists but has never run on real data is listed here. Nothing is removed from this file without the measurement or the deletion that closes it.
- O48, pretraining corpora: settled by owner policy, M56. Lumen relies on each default model's published licence and takes no legal position ([ADR 0019](adr/0019-commercial-default-models.md#decision-pretraining-corpora)); this is not legal advice.
- O49, confirm-tier read of the new default: done in M56, once per set (`benchmarks/results/m56-confirm-rust.md`, `benchmarks/results/m56-confirm-rmcp.md`). Retrieval and mock-LLM answer figures only; the abstention, judged-answer, learner-question and injection figures were not repeated.
