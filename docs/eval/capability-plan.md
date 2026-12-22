# Capability evaluation: plan, verdict format and build brief

Status: plan. No harness exists yet. It is built after the self-learning tracks (S7, S8, S10) and their deep review are merged, and runs once on Linux CI at one `main` commit.

| Document | Holds |
| --- | --- |
| `docs/research/self-learning-alternatives.md` | the market survey, licences, what can run under the house rules, and the shortlist |
| `docs/prereg/2026-12-16-capability-eval.md` | the fixed rules: conformance checks C1 to C20 with pass rules, head-to-heads H-B to H-J with metrics, margins, safety endpoints, stopping rules and the claim for each outcome |
| this file | how the verdict reads, and the brief for the build session |

## 1. Owner verdict format

The verdict is one file, `benchmarks/results/capeval/VERDICT.md`, written by `lumen-lab capeval verdict` from the results files alone. Nothing in it is typed by hand except the "Reading" paragraph, which may only restate rows.

### 1.1 Header

```
Capability evaluation, <date>
Commit: <sha>   Workflow run: <run id>   Prereg: docs/prereg/2026-12-16-capability-eval.md (+ addenda: <list or none>)
Hardware: GitHub ubuntu-latest, cgroup cap 5,800 MB and 4 CPUs
Data: dev only; reads ledger lines added: <n>; frozen-set hashes unchanged: yes/no
```

### 1.2 Headline (three lines, fixed wording)

```
Design built: <a> of <N> capabilities pass every conformance check; <b> fail at least one; <c> not built.
Design benefit: <d> of <M> efficacy hypotheses pass; <e> fail; <f> not measured.
Against the market: Lumen beats the best free rival on <g> of <K> comparisons, matches on <h>, trails on <i>, inconclusive on <j>, not run on <k>.
```

### 1.3 Capability table

One row per capability. Verdict words are fixed:

| Word | Meaning |
| --- | --- |
| **Reached** | every conformance check passes and every efficacy hypothesis for it passes |
| **Built, benefit not shown** | every conformance check passes; at least one efficacy hypothesis fails or is not measured |
| **Partly built** | at least one conformance check fails |
| **Not built** | the track is not merged at the evaluation commit |
| **Not measurable here** | the design promises it, and no free, LLM-free, dev-only test exists (named with the reason) |

```
| Capability | Design | Conformance | Efficacy | Verdict | Best rival and outcome | Evidence |
| L1 calibration and cut | 6.1 | C5 pass, C6 pass | H1 fail, H6 fail, H4 pass | Built, benefit not shown | MAPIE LTT: <outcome> | <files, run ids> |
```

Capabilities, in this order: capture; blind review; label model; unbiased estimates; L1 calibration and cut; drift control; gates and rollback; L0 exact memory; near memory; error routing; probes; consolidation; L2 re-ranker; L3 adapters; poisoning defences; privacy and no network; consent and sharing (local side); recipe evolution; frozen sets untouched. Commons (S9) and federated adapters (F9) are listed last as "Not measurable here" with the reasons in the survey.

### 1.4 Head-to-head table

```
| Comparison | Primary metric | Lumen | Best rival (chosen on selection data) | Δ (95% Holm interval) | Safety: Lumen / rival | Outcome | Claim allowed |
```

"Claim allowed" is the prereg's sentence for the outcome, filled in with the numbers, and nothing stronger. A rival that failed safety shows "fails safety" in its cell. A rival not run shows the reason (install, budget, licence).

### 1.5 Fixed sections after the tables

- **Where Lumen goes beyond the rivals.** Only capabilities with outcome "beats", or where every rival failed safety and Lumen passed, or where no shortlisted rival offers the capability at all (survey feature matrix, marked "documented, not measured").
- **Where Lumen trails.** Every "trails" row, each with the follow-up item it creates.
- **What this cannot show.** Fixed text from the prereg: simulated reviewers, planted retrieval signal, no real traffic repeat rate, no LLM systems, no closed services.
- **Reading.** At most five sentences, each pointing at a row.

## 2. Build brief (for one Sonnet build session; Opus reviews)

### 2.0 Before any code: licences and scans

1. For each rival package in `benchmarks/capeval/requirements.txt` (below), read its LICENSE from the installed wheel or the tagged repository and record it in `benchmarks/capeval/LICENSES.md` (name, version, licence, source URL). Stop and report if a licence forbids evaluation or publishing results.
2. Scan every rival package that is not already a dependency of this repository with the owner's scanner before installing it on any machine (owner's standing rule), read every high or critical finding, and record the verdict per package in the PR description. Do not add a package with a real finding.
3. Rivals are never imported by `lumen_lab` itself. They live in a separate requirements file installed only by the evaluation job, so the `python/uv.lock` of the product does not change. cleanlab (AGPL-3.0) is not used in this round.

### 2.1 Files

| Path | Content |
| --- | --- |
| `benchmarks/capeval/README.md` | how to run each job locally and on CI; links to the prereg |
| `benchmarks/capeval/requirements.txt` | pinned rivals with hashes: crowd-kit, mapie, crepes (or venn-abers), scikit-learn, nannyml, gptcache, onnxruntime, lightgbm, peft, setfit, presidio-analyzer, presidio-anonymizer, faker, optuna, and the HHEM, MiniCheck, LettuceDetect, AlignScore packages already used or added in `benchmarks/aggrefact/requirements.txt` |
| `benchmarks/capeval/LICENSES.md` | step 2.0 |
| `python/lumen_lab/capeval/__init__.py`, `cli.py` | `lumen-lab capeval <job>` subcommands; each writes one JSON file with `provenance` (commit, run id, repo-relative inputs, versions, peak RSS, wall time) |
| `python/lumen_lab/capeval/conformance.py` | C1 to C20 driver: starts `lumen serve` on a temp database, `lumen mock-llm`, drives HTTP, runs the named Rust tests (`cargo test --release -p <crate> <name>`) and records pass or fail per check |
| `python/lumen_lab/capeval/rivals.py` | thin adapters, one class per rival, the same interface per comparison; imports rival packages lazily |
| `python/lumen_lab/capeval/h2h_*.py` | one module per comparison H-B to H-J, reusing `lumen_lab.learnsim` generators and arms; no reimplementation of Lumen's own learners (they are called through `lumen learn ...`) |
| `python/lumen_lab/capeval/stats.py` | paired stratified bootstrap, Holm widening, outcome rule |
| `python/lumen_lab/capeval/verdict.py` | builds `VERDICT.md` from the JSON files (section 1) |
| `python/lumen_lab/capeval/tiers.py`, `tier_arms.py`, `h2h_tiers.py` | the engine at one hardware tier against itself at another (HT1 to HT5b of `docs/prereg/2026-12-17-hardware-tiers.md`), at a family level of 0.05 / 3; how to run in `benchmarks/tiers/README.md` |
| `python/tests/test_capeval_*.py` | unit tests on tiny synthetic fixtures: outcome rule, Holm, bootstrap determinism, each adapter with a fake rival, verdict rendering; no dataset rows |
| `.github/workflows/capeval-linux.yml` | the jobs below |
| `benchmarks/results/capeval/` | one JSON per job, `VERDICT.md`, a short README |

Engine code is out of scope. If a conformance check needs a hook the engine lacks, the check is recorded as "not checkable: <hook>" and listed for the owner; the build does not add the hook.

### 2.2 Hardware cap

Every learner and rival step runs as

```
sudo systemd-run --scope -p MemoryMax=5800M -p MemorySwapMax=0 -p AllowedCPUs=0-3 --uid=$(id -u) <command>
```

and the harness records peak RSS from the scope's `memory.peak`. An out-of-memory kill is the result "fails the laptop limit", not a retry.

### 2.3 Jobs (`capeval-linux.yml`, `workflow_dispatch` only, input `commit`)

| Job | Needs | Does | Timeout | Expected |
| --- | --- | --- | --- | --- |
| `build` | — | `cargo build --release -p lumen-cli`; pull the shipped xsmall model; upload the binary | 40 min | 15 to 25 min (warm cache) |
| `conformance` | build | C1 to C20 except C14, C19 | 60 min | 25 min |
| `labels` | build | H-B | 30 min | 10 min (the learn-sim full grid of 310 runs took 784 s) |
| `calibration-drift` | build | H-C, H-D | 45 min | 20 min |
| `memory` | build | H-E; needs the AggreFact dev text through the existing gated read | 60 min | 30 min |
| `rerank` | build | H-F | 20 min | 5 min |
| `adapter` | build | C14, H-G, H-J under the cap; reuses the `adapter-linux` steps | 330 min | 150 to 240 min (the largest unknown: PM-4 sets it) |
| `redaction` | build | H-H | 15 min | 5 min |
| `recipe` | build | C19, H-I (skipped as "not built" if S10 is absent) | 120 min | 60 min |
| `verdict` | all above, `if: always()` | stats, Holm, `VERDICT.md`, one artifact | 10 min | 2 min |

Jobs after `build` run in parallel. Expected wall time is about 4 to 5 hours, bound by `adapter`. All on free standard runners of a public repository: no paid minutes, no GPU.

### 2.4 Harness self-checks (a failure here is a harness defect, the only allowed rerun reason)

- S-1: the learn-sim `none` arm inside the harness reproduces V1 (68.20 within 0.1).
- S-2: each rival adapter, given the identical inputs twice, gives identical outputs (or, for rivals with internal randomness, is seeded and does).
- S-3: Crowd-Kit majority vote on the harness votes equals a direct count.
- S-4: GPTCache exact arm on a stream with no repeats serves nothing.
- S-5: LightGBM with zero rounds reproduces `none`'s order.
- S-6: the bootstrap with a fixed seed is byte-identical across two runs.
- S-7: no file under `benchmarks/results/capeval/` contains a string longer than 200 characters that also occurs in the dataset (scan run in the job before upload).

### 2.5 Order of work

1. Step 2.0, then `requirements.txt` and `LICENSES.md`.
2. `stats.py` and `verdict.py` with tests (they need no rival).
3. Conformance driver and its job.
4. Head-to-heads in the order rerank, labels, calibration-drift, redaction, memory, adapter, recipe (cheapest first, so the harness is proven before the long jobs).
5. One dry run on a branch with `--smoke` (seed 0, one subset, rivals at defaults) to check timing; smoke numbers are not committed or quoted.
6. Open the PR with the harness only. After review and merge, dispatch the full run on `main` once, commit its files and `VERDICT.md` in a second PR, and report the headline to the owner.

### 2.6 Done when

- The harness PR is merged with CI green and the self-checks in its tests.
- One full `capeval-linux` run on `main` finished; every job's file and `VERDICT.md` are committed with the run id.
- The owner has the headline and the capability table.

### 2.7 Rules the build must keep

DCO-signed conventional commits; no AI attribution; never commit CLAUDE.md, PLAN.md or `.claude/`; never touch release PR #16; no merging by the build session; dev splits only; no dataset rows or synthetic PII committed; repo-relative paths only; no paid GPU; no local LLM; no bare `git stash`.
