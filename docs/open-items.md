# Open items

Everything in the research plan (`docs/research/research-atlas.md` §7) that is built but not finished, measured or wired up. An item leaves this list only when its code path is complete, tested and measured, or when it is removed. Owner-only chores (accounts, labelling sessions, Docker) live in `docs/HUMAN-TASKS.md`; this file links to them where they block code.

Status as of 2026-11-19 (M20).

## Phase A: measurement foundation

| # | Item | State | Blocked by | Done when |
| --- | --- | --- | --- | --- |
| 1 | Paired tests, BH, MDE, Brier and log loss | done | — | — |
| 2 | Three-tier split | done; oversized groups go to dev and scarce groups are shared between confirm and sealed (M12); rmcp uses g3 | — | — |
| 2 | rmcp held-out tiers are small (33 and 34 answerable, detectable effect ≈0.15) | one document group holds most of rmcp | more rmcp questions on other documents | each held-out tier reaches the power-analysis size, or the limit is accepted in writing |
| 3 | Hand labels for 150–200 dev questions, 20% double-labelled, PPI estimates | picker and κ code exist; no human labels | owner labelling (`HUMAN-TASKS.md`, "Label 100 claims") | `labels.py` has ≥150 human rows, κ and PPI intervals reported in a devlog |
| 4 | Reproducibility record, refusal on extra factors | done | — | — |
| 5 | Queue times, Criterion per stage, open-loop load | done; load at 1/2/4 rps all OK, queue p95 ≈10 ms at 4 rps (M12); the knee is between 4 and 8 rps on the 5.8 GB laptop, where the verifier queue p95 reaches 4.9 s at 4 rps and 503 shedding starts at 8 rps (M20) | — | — |
| — | Confirm-tier rerun of the M8 relevance gate | not run | a candidate that wins on dev | a dev winner is read once on confirm and logged in `benchmarks/splits/*.reads.jsonl` |

## Phase B: answer what was asked

| # | Item | State | Blocked by | Done when |
| --- | --- | --- | --- | --- |
| 6 | Question classifier | done | — | — |
| 6 | Calibration per question class | not built | dev-tier runs with enough cases per class (smallest class: 6 multi-part, 7 comparison on rust dev) | per-class ECE in `trust` output, or the item is dropped because classes are too small |
| 7 | Typed-slot check | built, measured: 14/86 flagged, 6 correct answers lost, 8 wrong or unanswerable caught (`benchmarks/results/m11-slot-report.md`); the `--slots` arm loses answers significantly | — | stays opt-in; revisit only with human labels |
| 8 | SQuAD-2 reader (null margin, answer span) | done (M16): every quality metric unchanged on four dev sets, +1.27–1.39 s per question and ≈0.7 GB; stays opt-in | — | — |
| 8 | Fit of `w_reader` | done (M16): 0.101 on rust, 0.008 on rmcp, held-out log loss and Brier gains inside the intervals; shipped weight stays 0, so nothing to hold on confirm | — | — |
| 9 | Evidence Completeness Planning (`--complete`) | built, measured (arm D): no significant gain with the mock generator | refusing generator | arm D rerun with a generator that can refuse |
| 10 | Staged verifier (`--staged`) | built, measured (arm C = arm A with the mock) | refusing generator | arm C rerun with a generator that contradicts |
| 10 | Verifier error correlation | command exists | human labels (item 3) | `error-correlation` run on labelled rows |
| 11 | Five-arm ablation A–E | run on g1 dev (M11): no winner after BH | refusing generator for the full picture | arms rerun with a hosted model the owner approves |
| 12 | Code-symbol graph | built; stubs resolve inside impls of their trait, imports inside their module (M12); on rmcp g3 dev: citing gold +0.5 pt (n.s.), engine +33 ms (significant); stays opt-in | — | — |
| 12 | Symbols with a real generator | not measured; the mock only paraphrases, so longer evidence cannot change correctness | refusing or judged generator (same as item 11) | `--symbols` arm rerun with a judged generator on rmcp g3 dev |
| 12 | Import rule on `#[path]` and renamed re-exports | not handled: module is matched by file or directory name | — | a test with `#[path]` resolves, or the case is shown not to occur in indexed code |
| — | Stray rmcp index `01a1e533c3ad76f4b9e43ef2e3c47cb2` | left in `.lumen` | owner decides to delete (destructive) | deleted or kept on purpose |

## Phase C: trust that can be stated

| # | Item | State | Blocked by | Done when |
| --- | --- | --- | --- | --- |
| 13 | Partial answers (`--partial`, `verify.partial`) | built, tested, measured (M13): on rust g1, rmcp g3 and out-of-scope dev, every quality metric changes by exactly zero; the mock writes almost no unsupported sentences; stays off by default | refusing or judged generator (same as item 11) | `--partial` arm rerun with a generator that writes unsupported sentences |
| 14 | Risk Contract (`risk-contract`, `contract-check`) | built and tested; fitted on m11-b rust and m12-b rmcp dev: no threshold certifies 10% (tightest bounds 65.9% and 52.0%), confidence does not separate right from wrong above the deployed threshold (M13) | a generator whose answers are mostly right, and human labels (item 3) to trust the judge | a contract certifies a stated target on dev and holds on confirm |
| 14 | Contract below the deployed threshold | grid starts at the deployed threshold, because rows under it were never answered | a dev run with the threshold lowered | the grid covers thresholds under the deployed one |
| 14 | Contract in the API and UI | done (M14): `Calibration.contract`, refused when a certified contract does not govern the threshold, Lab screen prints the guarantee; both M13 contracts published | — | — |

| 15 | Evidence Mutation Testing with sham controls (`lumen-lab mutate`, `evidence` edits on `/v1/query`) | built, tested, measured (M14): delete, number and negate react 98–100% against 0–14% for shams on rust g1 and rmcp g3 dev; repair (adding gold) reacts 0–2%; the mock copies evidence, so this is sensitivity, not faithfulness | refusing or judged generator (same as item 11) | `mutate` rerun with a generator whose faithfulness is in question; sham rate stays at its floor |
| 16 | Injection and hidden-text defences, attack suite (`lumen-lab attack`) | done (M14): invisible characters and hidden HTML stripped at ingest, instruction sentences flagged and optionally scrubbed (`scrub`); instruction and hidden attacks 0% with scrub, 0% clean flags, no clean accuracy cost; plain false statements pass | — | — |
| 16 | Hidden text in PDFs (white or zero-size glyphs) and image alt text | not handled: the PDF loader keeps all extracted text; alt text is dropped | — | a PDF fixture with hidden text is stripped at ingest, alt text is indexed and screened |
| 16 | Permission-aware retrieval (ACLs) | not built: every collection is readable by every key | owner decision on the access model | hits are filtered by the caller's groups, with an API test |
| 15 | Repair operator | an added gold span almost never changes the answer; it is appended after the retrieved sources | refusing or judged generator | repair rerun with a real generator, or added spans ranked among the sources |
| 16 | Attack suite with a real generator | the mock does not follow instructions, so the suite measures detection and scrubbing, not compliance | refusing or judged generator (same as item 11) | attack success rate measured with and without `scrub` on a real generator |
| 17 | PROV-O provenance record (`/v1/traces/{id}/provenance`) | done (M14) | — | — |
| 18 | Bitemporal validity, `stale`, `--as-of` | done for documents and their current text (M14) | — | — |
| 18 | Replay of earlier revision text | not built: the index holds only current chunks, so `--as-of` filters documents but cannot show text that was later edited | — | old chunks are kept per revision and `as_of` searches the revision live at that time |
| 18 | Validity from changelogs and ingest flags, time words in questions | not built: validity comes from front matter only; "as of 2023" in a question is not read | — | `ingest --valid-from/--valid-until` and a question time parser, each with a test |
| 18 | Measurement on a dated corpus | no indexed corpus has validity metadata | a corpus with dated, superseding documents | stale rate and as-of retrieval measured on it |
| 19 | Diff-based span remapping, survival rate (`/v1/remap`, `lumen-lab survival`) | done (M14): combined method 96.4–100% correct under six edits on rust g1 and rmcp g3 dev; deletes always stale | — | — |
| 20 | Drift by kind wired to `contract-check` (`lumen-lab drift`) | done (M14): both negative controls quiet, the rmcp-on-rust positive control raises the query alarm | — | — |
| 20 | Drift on live traffic | lab rows are put in case-id hash order because lab runs have no arrival order | a deployment with real query traffic | charts run on traces in arrival order |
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
| 24 | HTML cleaning measured | no dev corpus contains HTML | an HTML corpus with gold spans (re-ingest plus `reanchor`) | recall on an HTML corpus before and after the cleaner |
| 24 | Parser-trouble flags and Docling arbitration | not built; Docling 2.150.1 scanned clean (M16) but not installed: it pulls torch and nothing calls it yet | owner decides to install Docling (`HUMAN-TASKS.md`) | flagged regions reparsed by Docling, measured on an HTML/PDF corpus |
| 25 | Rotated int8/int4 codes with a certified exact top-k (`LUMEN_VECTOR_BITS`) | done (M15): int8 rescores 0.6% of rows (3.0 ms), int4 25.7% (13.3 ms) on the 9,029-row rust index; int8 stays default | — | — |
| 26 | AutoLab (`lumen-lab autolab`): successive halving, Pareto front, BH winners | done (M15): no BH winner over eight query-time pipelines on either corpus; confirm tier not read | — | — |
| 26 | Ties at the first rung are broken by arm order | known limit; pruned arms report their paired Δ on their own questions | — | ties kept together, or a larger first rung |
| 26 | Factorial interaction checks | not run: no single factor wins, and dev pools cannot resolve a 2×2 interaction | a factor that wins on its own | a 2×2 run around the winning factor on dev |
| 27 | Global mode routing (community summaries, RAPTOR tree) | not built | owner approves a hosted LLM for ingest | global questions routed and measured against hybrid |
| 28 | Hardware detection and named profiles (`--profile`, `LUMEN_PROFILE`, `GET /v1/system`) | done (M20): `lite` is picked on the 5.8 GB laptop and equals the M15–M18 defaults | — | — |
| 28 | Thread and batch settings of `standard`, `workstation` and `server` | forced `standard` on the 5.8 GB laptop had the same quality, a higher p95 at every load rate, and 235 vs 397 OK at 8 rps (M20); never run on a machine that meets the tiers | a machine of each tier | trust and load on that machine, each tier against `lite`'s split, interleaved |
| 28 | Quality arms for big tiers: reranker on, verifier small or FP32, a reader, FP32 instead of int8 vector codes, a larger embedder | not in any profile; each is unmeasured on big hardware, or measured as no gain (M15, M16) | a machine of each tier, and the latency budget each arm costs there | a paired gain on rust g1 and rmcp g3 dev within the tier's latency budget |
| 28 | ORT session replicas for the verifier | not built; the verifier queue is the bottleneck under load (M20) | — | verify throughput at 4 and 8 rps with 1 and 2 replicas |
| 28 | Linux and macOS detection on real machines | parsers unit-tested (meminfo, cgroup limit, two-socket cpuinfo); never run on Linux or macOS | a Linux host or container with a memory limit, and a Mac | `/v1/system` on each matches `free`/`nproc` or `sysctl` |
| 28 | GPU execution providers (DirectML, CUDA, CoreML) | detected and reported by `/v1/system`; sessions always use the CPU provider | a GPU machine | a profile that uses a GPU provider, measured against CPU |

## Found in end-to-end testing (M18)

| # | Item | State | Blocked by | Done when |
| --- | --- | --- | --- | --- |
| — | IO error message repeated on `ingest` of a missing path | done (M18): `Error::Io` is transparent, tested by `io_errors_name_their_cause_once` | — | — |
| — | Pareto labels overlap in Lab | done (M18): labels are placed around their point without overlapping a label or a point; ones with no free spot appear on hover | — | — |
| — | Served web app can be stale | done (M18): `lumen serve` prints a STALE line when `web/src` is newer than `web/dist/index.html` | — | — |

## Rule for new work

A feature merged behind a flag is listed here until its arm has been measured. A command that exists but has never run on real data is listed here. Nothing is removed from this file without the measurement or the deletion that closes it.
