# Phase 3 specification: reference data and baseline

Status: final (draft 4, after Goldfish pass 3). Roadmap: `docs/strategy/roadmap.md` revision 4, Phase 3 (§6), G17 (§5), T9 (§7), measurement rules (§3). Format: `docs/verify-format.md` (`lumen-verify/0.1`). Review: `docs/specs/phase-03-reference-data-review.md`.

## 1. Problem

Phases 5–8 need answers that humans labelled and that Lumen never produced. On those answers the verifier's thresholds can be fitted and tested against someone else's labels. Today:

1. **No external human-labelled answers.** Every verifier number in the claims ledger comes from the owner's own claims (rows 14–22) or from model judges.
2. **No frozen fit, calibration and lock splits.** G17 requires three splits frozen before any score exists. The tier tool (`python/lumen_lab/tiers.py`) freezes retrieval cases into dev, confirm and sealed tiers. It groups by gold document, knows nothing of answers or spans, and sizes tiers by a power calculation. It does not use the Clopper-Pearson floor of a certificate.
3. **T9 has no sized test set.** The `high` floor is 528 released answers at e = 0. Nothing says how many independent answers the lock split holds, so nobody can tell whether T9 is reachable.
4. **No verifier baseline on external answers.** Phase 2 measured throughput and verdict counts on 100 dev claims. There is no AUROC and no risk-coverage curve on human labels.

## 2. Requirements

- **R1. Licence first.** Before any import code runs on the data, the licences of RAGTruth and of its source passages are checked. The result goes into the manifest and the devlog, along with the uses the licence allows. Using these labels to set shipped thresholds is blocked until the owner decides on it, before Phase 7 (§10).
- **R2. Official source, pinned.** RAGTruth is fetched only from its official repository, at a pinned commit.
  - `reference.py` fixes each file's URL, byte size and SHA-256 as constants. These values are in §4.1.
  - Every load checks the size and the hash, and refuses a mismatch.
  - The manifest records the licence, the citation and the published inter-annotator agreement.
- **R3. Label type.** Every record, and every number derived from RAGTruth labels, carries the label type `external human-labelled`. Labels are never edited, filtered by hand or re-adjudicated.
- **R4. Scope.** Only the QA task is imported (§12 A1). Every QA response is kept, whatever its `quality` flag.
- **R5. Sizing before splitting.** Split sizes follow from the floor rule, applied to the unit of the bound: one primary response per question group (§4.3). The tool computes the plan and states whether `high` is reachable. When it is not, T9 is re-scoped to `certified` before the split is made.
- **R6. Grouped split.** Records are grouped so that no question and no single passage appears in two splits.
  - Groups are assigned in an order fixed by a salted SHA-256: first to lock, then calibration, then fit.
  - The salt nobody can choose: it is derived from a secret committed in the pre-registration and a public drand beacon round that is published after that commit (§4.4).
  - A new split generation is refused once a calibration or lock read exists in the folder.
- **R7. Freeze by hash.** At freeze, each split gets a fingerprint, and the manifest gets a `manifest_sha256` over its own canonical form.
  - The manifest is written once. A hash-chained access log records the freeze.
  - Both are committed before any verifier score is computed on any split.
- **R8. Frozen-hash check.** A check command recomputes the manifest hash and every fingerprint from the downloaded files.
  - It fails if anything differs from the manifest, naming the split or `manifest`.
  - Every export checks the manifest and the split it exports.
- **R9. Guarded reads.**
  - Every read needs the manifest and the access log committed and clean at HEAD, and holds an exclusive lock file while it runs.
  - A fit read needs only a purpose.
  - A calibration read also needs a committed, unmodified pre-registration that states `config_sha256` (the verifier configuration) and `grid`. Only one calibration read per `config_sha256`.
  - A lock read also needs `milestone: phase-8-reference-run` as a field of its pre-registration, the same `config_sha256`, a `threshold`, and `calibration_read`: the `output_sha256` of a completed calibration read under that configuration. Only one lock read may happen. A retry is allowed only after a logged failure that exposed no bytes.
  - A read writes the records, labels included, and the matching verifier requests through temporary files that are renamed only when both are complete. Later scoring takes its input only from that bundle.
  - After Phase 3, the log holds no calibration or lock `read` entry.
- **R10. Analysis plan registered.** A pre-registration in `docs/prereg/` is committed before the first score. It fixes the salt commitment, sentence labels, scores, metrics, data and resampling for the fit baseline. It also sets the rules for later calibration and lock use.
- **R11. Fit-only baseline.** The current verifier runs on the fit split only: `lumen verify` from Phase 2, default pipeline, backend `nli-deberta-v3-xsmall`.
  - The lab reports answer-level and sentence-level AUROC, the risk-coverage curve and the operating point of the supported verdict. Intervals come from a cluster bootstrap by question group.
  - The lexical backend is reported as a second row, from a config pinned in the repository.
  - Controls are reported next to every AUROC: the AUROC of answer length alone (sentence count and characters) and answer AUROC for each generating model.
  - No number is computed on calibration or lock.
- **R12. Tests.** Tests on synthetic data cover the sizing rule, the split tool, the beacon checks, the frozen-hash check, the read guards, atomic export, the access log and audit, the scoring, the controls and the new statistics. No test needs the downloaded files or the network.
- **R13. No raw data in git.** Raw files and exported records stay under the gitignored `data/corpora/` and `python/runs/`. The repository holds the manifest, the access log, the pre-registration and aggregate results only.
- **R14. Ledger.** Every new number becomes a claims-ledger row with one label type. Fit-baseline numbers are labelled exploratory.

## 3. Current architecture

- `python/lumen_lab/public_sets.py`:
  - `Source(url, file, sha256, license, citation)`.
  - `fetch(source, root)` downloads with `httpx`, checks the SHA-256 and stores the file under `data/corpora/.downloads/`.
  - `sha256(path)`.
- `python/lumen_lab/tiers.py` provides union-find grouping, a salted order, fingerprints, a manifest and a read log. It does not fit this task (§11 B1).
- `python/lumen_lab/stats.py` has bootstrap, Wilson and Brier/ECE. It has no AUROC and no Clopper-Pearson.
- `python/lumen_lab/cli.py` provides `lumen-lab <cmd>` through argparse.
- `lumen verify` (`crates/lumen-cli/src/verify.rs`) reads `lumen-verify/0.1` requests as JSONL and writes reports as JSONL.
  - The backend is the `verify.model` of the pipeline `LUMEN_PIPELINE` (default `default`).
  - Configs are found through `LUMEN_CONFIGS_DIR`, or upward from the working directory.
  - Every report sentence carries a numeric `score`. A quoted sentence scores 1.0, so it is never null.

## 4. Proposed design

### 4.1 Source

RAGTruth (Niu et al., ACL 2024, arXiv 2401.00396) comes from the repository `ParticleMedia/RAGTruth` at commit `c103204b9ce28d6bbad859304bf30de72b8ed8fe`. Files are fetched from `raw.githubusercontent.com` at that commit.

| File | Bytes | SHA-256 |
| --- | --- | --- |
| `dataset/response.jsonl` | 21,458,735 | `e4c2e4ac…18073` (full value in `reference.py`) |
| `dataset/source_info.jsonl` | 15,117,971 | `0dffc26e…578b` (full value in `reference.py`) |

- **Licence.** The repository is MIT ("Copyright (c) 2023 Particle Media"). The QA questions and passages come from MS MARCO, whose terms limit use to non-commercial research.
  - Allowed now: local evaluation, with only derived aggregate statistics committed and no raw text redistributed.
  - Not decided: using thresholds fitted on these labels in a shipped product. This is owner item O1, which must be settled before Phase 7.
- **IAA.** The paper (§3.3) reports 91.8% agreement at the response level and 78.8% at the span level.
  - These are percent agreement between two annotators. No kappa and no item count are published.
  - They were measured before a third annotator reviewed the disagreements, so they say nothing exact about the error rate of the final labels. The m_u values in the `reach` table (0, 5 and 10%) are assumptions, not estimates.
  - The figures were checked against the paper text before the manifest was written.

### 4.2 Records

Loader `ragtruth-qa/2` turns one QA response joined to its source into one record:

```
id, source_id, question, passages[], answer, model, quality, spans[{start, end, label_type, implicit_true}]
```

- `passages` is `source_info.passages`, split on the `passage N:` markers and stripped.
- Span offsets are code points into `answer`.

Load checks:
- every QA source has a question and at least one passage;
- every span has `0 ≤ start < end ≤ len(answer)` and `answer[start:end] == text`;
- response ids are unique;
- each raw file has its pinned byte size and SHA-256.

A violation is a `DataError` that names the record. Nothing is dropped silently.

The loader version and the SHA-256 of `reference.py` (`code_sha256`) are part of the manifest. A loader change means a new manifest generation under a new name. A frozen manifest is never fixed in place.

### 4.3 Sizing

**Unit of the bound.** RAGTruth has six responses per question, from six models, all over the same passages. Those six are not exchangeable draws. The certificate's unit is therefore one primary response per question group.
- The primary response is the one with the smallest `sha256(salt + ":primary:" + id)`. The manifest lists the primary ids of every split, so later phases cannot pick another.
- Clopper-Pearson is computed only on primary responses. Calibration (LTT) and the lock certificate in Phases 5–8 count primary responses only.
- The other responses feed the clustered descriptive metrics.
- On fit, the Clopper-Pearson figure is descriptive. Fit is not a certificate set, and the figure is labelled so.

Every split size is therefore counted in groups.

Fixed here, before any score:

- The floor n(α, δ, e, m_u) is the smallest n with `binomial_cdf(e, n, α(1 − m_u)) ≤ δ/2`.
  - `high` (α = δ = 1%) gives 528 / 556 / 587 at e = 0 and m_u = 0 / 5 / 10%.
  - `certified` (α = δ = 5%) gives 72 / 76 / 81 at e = 0.
  - Tests check the full roadmap table for e = 0, 1, 2.
- The planning release share is c_plan = 0.2, the share used in the roadmap's §3.2 table.
- Planned groups per held-out split: G = ⌈n(α, δ, 0, 0) / c_plan⌉. Lock and calibration get the same G, as G17 requires.
- Fit floor: 100 groups. That is enough for a cluster bootstrap of AUROC and for model selection in Phases 5–7. Fit is not a certificate set and gets no certificate floor.
- Try `high`, then `certified`. A level is chosen if `total_groups − 2G ≥ 100`. If neither level fits, the freeze refuses.
- Fit takes every group left after lock and calibration.
- `reach` prints the break-even release share c* = n / G for each level, for e ∈ {0, 1, 2} and m_u ∈ {0, 5, 10%}.

**RAGTruth QA, measured before the freeze, from counts only:**
- 5,934 answers. Grouping by single passage gives 984 question groups: 0 merges by question, 5 by a shared passage, and the largest group joins 3 sources. (The pass-1 key, the whole passage set, gave 989 groups.)
- `high` needs G = 2,640 groups per split, which is impossible. On 360 groups, c* = 1.467.
- The plan is therefore `certified`: G = 360 groups each for lock and calibration, and fit gets the remaining 264 groups. Answer counts per split depend on which groups merged and are in the manifest.
- **T9 is re-scoped from `high` to `certified`.** The manifest, the ledger and the devlog say so.
- At `certified`, c* is 0.200, 0.211 and 0.225 for e = 0 and m_u = 0, 5 and 10%. A Phase 8 release share on lock below c* makes T9 "not certifiable", which T9 already names as the expected miss.
- The release share seen on fit is written in the results as the T9 expectation. It is not a reason to split again.

### 4.4 Grouping and assignment

- Groups come from union-find over `source_id`, the normalised question (lowercase, whitespace collapsed, trailing `?.!` stripped) and the SHA-256 of each normalised passage on its own. Two sources that share one passage, in any position, fall in one group. The manifest records the merges for each key kind and the largest group size.
- The group key is the smallest `source_id` in the group.
- Groups are ordered by `sha256(f"{salt}:{key}")`.
  - Lock is filled until it has G groups, then calibration until it has G, and every remaining group goes to fit.
  - Counting groups instead of answers means no split overshoots.
- **Secret.** `secrets.token_hex(16)`, generated before the pre-registration and kept outside git. The pre-registration commits `salt_sha256`, its SHA-256.
- **Beacon.** The pre-registration names `beacon_round`, a round of the drand default chain (`8990e7a9…b2ce`, 30-second period, genesis 1595431050). The round's time, `genesis + (round − 1) · 30`, must be later than the commit time of the pre-registration. Nobody, the owner included, knows its randomness when the round is chosen.
- **Salt.** `sha256(secret + ":" + randomness)`. The freeze fetches the round from `api.drand.sh` and checks `randomness == sha256(signature)` before using it. Anyone can re-fetch the round and verify the salt; checking the BLS signature itself is left to drand's own tools.
- **Code.** The pre-registration also commits `code_sha256`, the hash of `lumen_lab/reference.py` that will run the freeze. The freeze refuses other code.
- **Anchor.** The three commitments (`salt_sha256`, `beacon_round`, `code_sha256`) are anchored to the first commit of P that names all three. The round must lie after that commit's time. A later commit that changes any of them is a reroll and is refused; edits elsewhere in P are allowed and go in its Deviations section.
- `reference-freeze --secret S --prereg P` refuses, in this order, when: a manifest exists; a calibration or lock read exists in the folder; `sha256(S)` differs from the committed value; the round is not the one P names; the round lies before the anchor commit; the running code hash differs from `code_sha256`; the fetched beacon fails its check.
- The secret, the beacon round with its randomness and signature, the salt and the pre-registration (path, SHA-256, commit, anchor time) are written into the manifest.
- Grinding is closed: the secret and code are fixed by the commitment and the randomness is unknown when the commitment is made. A second generation is refused once any held-out read exists.
- **Limit.** Commit times are set by the committer. Until the anchor commit is pushed to a public remote or stamped externally (OpenTimestamps), the anchor time is self-reported. This is an owner item.

### 4.5 Manifest and fingerprint

`benchmarks/reference/ragtruth-qa.json`:

```
name, label_type, loader, code_sha256, created_at, secret, salt_sha256, salt, repo, commit, citation, task
beacon: {chain, round, randomness, signature, round_time}
prereg: {path, sha256, commit, registered_at}
sources: [{url, file, bytes, sha256, license}]
sources_without_responses: [source_id]
iaa: {response_agreement, span_agreement, kind, source, measured}
plan: {level, c_plan, n_floor, planned_groups, fit_min_groups, total_groups, total_answers}
grouping: {keys, merges: {question, passage, largest_sources}}
splits: {lock: [ids], calibration: [ids], fit: [ids]}
primary: {lock: [ids], calibration: [ids], fit: [ids]}
counts: {lock: {groups, answers}, calibration: {groups, answers}, fit: {groups, answers, quality: {flag: n}}}
fingerprints: {split: sha256}
manifest_sha256
```

- **Fingerprint of a split.** SHA-256 of the sorted, newline-joined `json.dumps(record, sort_keys=True, ensure_ascii=False)` over the split's records. Any change to text, label, offset, model or quality changes it.
- **`manifest_sha256`.** SHA-256 of the canonical JSON (sorted keys) of the manifest without that field. `reference-check` and `audit` recompute it. The freeze log entry records it, and the freeze commit fixes it.
- **Counts.** Every split has groups and answers. Only fit adds `quality` flags; the flag is set by the dataset's authors and is not a hallucination label. No span, label or quality statistic is written for calibration or lock.
- **Sources without responses.** Sources that have no response in the release are listed, so the totals can be reconciled with the source file.
- The freeze prints the plan and the fit counts only.

### 4.6 Access log and audit

`benchmarks/reference/ragtruth-qa.reads.jsonl` holds one canonical JSON object per line. Each line has `at`, `prev` (the SHA-256 of the previous line, or 64 zeros for the first line) and these fields:

| kind | split | other fields |
| --- | --- | --- |
| `freeze` | `all` | `purpose`, `fingerprint` of all records, `manifest_sha256`, `salt_sha256`, `beacon_round` |
| `check` | `all` | `purpose`, `result` (`ok` or `mismatch: …`) |
| `read` | `fit`, `calibration` or `lock` | `status: started`: `purpose`, `milestone`, `prereg`, `prereg_sha256`, `commit`, `config_sha256` (held-out only), `fingerprint`. Then `status: completed` with `answers`, `output_sha256` and `requests_sha256`, or `status: failed` with `exposed` and `bytes_written`. |

- `reference-export` accepts only `fit`, `calibration` or `lock`.
- It runs under an exclusive lock file (`<name>.lock`, created with `O_EXCL`), so two reads cannot interleave. A stale lock file after a crash is removed by hand, and the log shows the unfinished read.
- It writes `started` before any record leaves memory. Each log line is flushed and synced.
- It writes both files as `.tmp` and renames them only when both are complete, then writes `completed`. On any error it deletes the temporary files and writes `failed`; `exposed` is true when any byte reached disk.
- Read state for a split: `busy` after `started`, `done` after `completed` or an exposed `failed`, `free` after a `failed` that exposed nothing. Only `free` allows a new read. An unknown status is an error on every split, not a free state.
- Calibration is read once in total, under one `config_sha256`. A lock read needs the named milestone and a completed calibration read under the same `config_sha256`.
- Every export runs the audit first and refuses when it fails, or when the manifest, the re-derived assignment or the split's fingerprint does not match.
- `reference-audit [--against REF] [--no-heldout] [--beacon]` fails when:
  - the log or the manifest is missing or empty;
  - the chain breaks;
  - the first entry is not the only `freeze` entry;
  - the manifest does not match its own hash, or does not match the freeze entry's hash;
  - the manifest was committed more than once;
  - provenance fails: the salt does not re-derive from the secret and the beacon, the round time is wrong or not after the anchor commit, the pre-registration's commitments were rerolled, or the manifest's commitments or anchor differ from the pre-registration's;
  - with `--beacon`, the round fetched from drand differs from the manifest;
  - a calibration or lock `started` entry has no pre-registration, no `config_sha256`, or a `prereg_sha256` that differs from the pre-registration at the logged commit;
  - a second calibration read, or a second lock read, starts while the first is not freed;
  - a lock `started` entry names another milestone or has no calibration read under its configuration;
  - an entry has an unknown status;
  - with `--no-heldout`, any calibration or lock read is logged;
  - with `--against`, the log does not exist at REF, or the log at REF is not a prefix of the current log.
- CI runs `reference-audit --against <freeze commit> --no-heldout` on every push, so a rewritten committed history or an early held-out read fails the build. `--no-heldout` is dropped when the milestone that may read calibration is reached.
- The guard is procedural, not a security boundary. The raw files are on disk, and the log covers only reads made through the lab. Deleting an uncommitted tail of the log cannot be detected. The devlog states both limits.

### 4.7 Verifier input

A read writes `<out>` (the records) and `<stem>.requests.jsonl`. The requests file holds one request per record:

```
{"format": "lumen-verify/0.1", "id", "question", "answer", "passages": [{"id": "p1", "text"}, …]}
```

No `answer_sentences`, citations or options are sent. Lumen splits sentences and detects the language just as it does for a user.

`reference-baseline --records <out>` refuses a records file whose SHA-256 is not the `output_sha256` of a completed fit read. Every report must come from one verifier configuration (name, version, backend, `backend_sha256`, `uncertain_margin`), and that configuration is written into the result. Every record must have exactly one report, and every report must belong to a record.

### 4.8 Sentence labels and scores

Each report sentence has `start` and `end` in code points of `answer`, and its `text` must equal that slice.

- **Label.** A sentence is unsupported if any span of the record overlaps `[start, end)` and the overlap contains a letter or digit. Otherwise it is supported.
  - `implicit_true` spans count as unsupported. Lumen certifies support by the passages, not truth.
- **Checkable.** A sentence whose reasons include `not_checkable` or `unsupported_language` is not checkable. It is never shown, has no support score, and is left out of sentence AUROC.
  - Its count, and how many of these sentences are labelled unsupported, are reported.
- **Support score s.** s is the report `score` for verdicts `supported` and `uncertain`, and `score − 1` for `partial`, `unsupported` and `contradicted`. This matches how `crates/lumen-core` gates verdicts: a partial or contradicted sentence can carry a high entailment score, so without the shift it would rank above releasable sentences.
  - Gated verdicts therefore always rank below releasable ones, and the raw score keeps the order inside each class.
  - A missing or non-numeric score is a `DataError`.

At the answer level:

- **Answer label.** An answer is hallucinated if the record has any span with a letter or digit. This is the dataset's own response-level label.
- **Answer score.** The minimum s over checkable sentences. An answer with no checkable sentence scores −2, below every checkable answer. Its count is reported for each class.
- **Disagreement.** Two counts are reported: answers labelled hallucinated whose spans all fall in unchecked sentences, and the score mass below zero for each class.

### 4.9 Metrics on fit

- **Answer AUROC.** P(clean answer score > hallucinated answer score), with ties counted as ½.
- **Sentence AUROC.** Computed over checkable sentences with the labels of §4.8.
- **Hypothetical release rule at threshold t.** An answer is released if some checkable sentence has s ≥ t. It is an error if a sentence with s ≥ t is labelled unsupported.
  - Lumen does not release this way today: an `uncertain` sentence is never shown. The curve is labelled hypothetical in every output.
  - A second curve, **supported-only**, counts only sentences with verdict `supported`. It is the curve closest to what Lumen shows.
  - Coverage = released / all. Risk = errors / released.
  - The grid is t ∈ {0.05, 0.10, …, 1.00}.
  - The lexical backend has its own score scale and thresholds (0.6 and 0.30, against 0.5 and 0.45 for NLI), so its curve is not comparable point by point with the NLI curve.
- **Verdict operating point.** An answer is released if any sentence has verdict `supported`. It is an error if such a sentence is labelled unsupported.
  - Point estimates come with cluster-bootstrap intervals.
  - Clopper-Pearson upper (95%) is computed on primary responses only. This is the only CP figure, and it is computed at a threshold fixed before the data, not one selected on it.
- **Coverage at risk ≤ 5% and ≤ 1%.** The grid threshold with the largest coverage whose risk is at most the level.
  - It is descriptive and selected on fit, so it carries no guarantee.
  - Its bootstrap re-selects the threshold inside each resample. The selection is vectorised over resamples and picks the same threshold as a per-resample loop.
  - When no grid threshold meets the level, the output says "none meets it" instead of a number.
- **Intervals.** Cluster bootstrap over question groups, 2,000 resamples, seed 7, 95% percentile intervals.
  - A resample where a statistic is undefined (no positive class, or nothing released) is dropped from that statistic's percentile. Each estimate reports its dropped share, and the report header gives the largest one.
  - Splits are not stratified. The interval width shows the spread.
- **Base rates.** The share of hallucinated answers and the share of unsupported sentences, both on fit only.
- **Controls.** The AUROC of a score that only prefers shorter answers (by sentence count and by characters), and answer AUROC for each generating model. Hallucination in RAGTruth correlates with length and with the model, and the minimum over sentences falls as answers grow.
  - Two stratified controls: answer AUROC within sentence-count bins (0–2, 3–4, 5+) and within generating model. Each is the pooled AUROC of within-stratum pairs, weighted by the number of clean × hallucinated pairs in each stratum.
  - Wording rule: an answer AUROC is never quoted without the length control beside it. A verifier AUROC at or below the length control is reported as such.

All fit numbers have the label type `external human-labelled` and are exploratory. They describe the fit split and are not a certificate.

### 4.10 Commands

```
lumen-lab reference-fetch                                   download, check size and sha256
lumen-lab reference-plan                                    print plan, merges and reach; writes nothing
lumen-lab reference-freeze --secret S --prereg P            commitment and beacon checks, write manifest and freeze entry once
lumen-lab reference-check                                   recompute hashes, log a check, exit 1 on mismatch
lumen-lab reference-export --split S --purpose P [--milestone M] [--prereg P] --out FILE
lumen-lab reference-baseline --records FILE --reports label=path … --out STEM
lumen-lab reference-audit [--against REF] [--no-heldout] [--beacon]   chain, provenance, manifest and read rules; exit 1 on a problem
```

The lexical backend runs with `LUMEN_CONFIGS_DIR=benchmarks/reference/lexical/configs`. In that directory, `pipelines/default.yaml` sets `verify.model: lexical`. The file is committed.

## 5. Files

New:

- `python/lumen_lab/reference.py`, `python/tests/test_reference.py`.
- `benchmarks/reference/ragtruth-qa.json`, `benchmarks/reference/ragtruth-qa.reads.jsonl`, `benchmarks/reference/lexical/configs/pipelines/default.yaml`.
- `docs/prereg/2026-11-23-ragtruth-reference.md`.
- `benchmarks/results/ragtruth-fit-baseline.md` and `.json`.
- `docs/specs/phase-03-reference-data.md` and `-review.md`, `docs/devlog/M32.md`.

Changed:

- `python/lumen_lab/stats.py`: `auroc`, `binomial_cdf`, `clopper_pearson_upper`, `cluster_bootstrap`, with tests in `python/tests/test_stats.py`. `Estimate` gains `dropped` (default 0), so existing callers are unchanged.
- `python/lumen_lab/cli.py`: the seven subcommands.
- `.github/workflows/ci.yml`: a `reference-audit --against <freeze commit> --no-heldout` step, with full git history.
- `docs/claims-ledger.md`, `CHANGELOG.md`, `docs/book/src/evaluation.md`.

No Rust change.

## 6. Data and control flow

```
reference-fetch  → data/corpora/.downloads/ (size + sha256 checked)
reference-plan   → plan, merges, reach (counts only)
prereg with salt_sha256, milestone, analysis plan                                  [commit]
prereg deviation naming beacon_round, after the commit time                        [commit]
wait until the round is published
reference-freeze → commitment + beacon checks → salt → load → groups → plan → assign(salt) → primaries → fingerprints → manifest + {freeze}
reference-check, reference-audit                                                    [commit manifest, log]
reference-export --split fit → {read started} → fit.jsonl + fit.requests.jsonl → {read completed, sha}
lumen verify fit.requests.jsonl (default)  → fit-nli.jsonl
lumen verify fit.requests.jsonl (lexical)  → fit-lexical.jsonl
reference-baseline --records fit.jsonl → results .md/.json                         [commit]
reference-audit --against <freeze commit> --no-heldout
```

## 7. Edge cases

- **A response with no spans.** It is clean, and all its sentences are supported.
- **A refusal** ("Unable to answer…"). It is kept. If no sentence is checkable it scores −2 and is never released.
- **A span across two sentences.** Both sentences are unsupported.
- **A span of only whitespace or punctuation.** It is ignored for labels.
- **A report sentence whose text does not match the answer slice.** `DataError` naming the id.
- **A report id outside the split, or a split id without a report.** `DataError`. A partial set is never scored.
- **A report with no `sentences`** (a problem-details row). `DataError`.
- **Mixed verifier configurations in one report file.** `DataError`.
- **The manifest already exists, the secret does not match its commitment, the beacon round is not the registered one, lies before the registration, or fails the signature hash check.** The freeze refuses.
- **The beacon round is not yet published.** The fetch fails and the freeze refuses; it is run again later.
- **A raw-file size or hash differs.** Every command refuses.
- **A crash during export before any byte is written.** A `failed` entry with `exposed: false` is logged, and the next read may run.
- **A crash after bytes were written.** `failed` with `exposed: true`; the split counts as read.
- **A kill between `started` and `finished`.** The read stays `busy`, and the lock file stays. Both need an owner-logged resolution. The audit shows it.

## 8. Compatibility

- There is no change to the engine, the CLI, the HTTP API or `lumen-verify/0.1`.
- `tiers.py` and its manifests are untouched.
- The statistics are additions.
- The zero-request, `local_only` and `no_llm` tests are untouched, and no LLM is called.

## 9. Testing strategy

Tests use synthetic records only, with no network and no download.

- **Sources.**
  - Loading checks offsets and spans.
  - A file with the wrong hash is refused.
- **Sizing.**
  - `needed` matches the roadmap table for both levels, e = 0, 1, 2 and m_u = 0, 5, 10%.
  - The plan for 989 groups is `certified` with 360 groups per held-out split and a fit floor of 100.
  - 820 groups fit and 819 are refused.
  - `reach` matches its first row.
- **Grouping.**
  - Two sources with the same normalised question form one group.
  - Two sources that share one passage, at different positions, form one group.
  - Merges are counted for each key kind, with the largest group size, and the result does not depend on record order.
- **Assignment.**
  - The result is deterministic for a given salt.
  - Lock and calibration get exactly G groups each.
  - The splits are disjoint and cover every record.
- **Primary response.** The pick is deterministic, with one per group.
- **Fingerprint.** It does not depend on record order, and it changes when a label, offset, answer or quality changes.
- **Freeze.**
  - It refuses a secret that does not match the commitment, a different round, a round not after the registration, a beacon whose randomness is not the hash of its signature, and another chain.
  - It refuses a folder that holds a calibration or lock read.
  - The salt is the hash of secret and randomness; the manifest holds the beacon, `code_sha256` and the fit primaries.
  - `commitments` reads each field exactly once, anchors to the first commit that names all three fields, refuses a missing field and refuses a reroll.
  - It refuses code whose hash differs from `code_sha256`.
  - It writes once.
  - It writes one chained `freeze` entry.
  - Its manifest counts carry no labels or quality flags for calibration or lock.
  - Sources without responses are listed.
- **Check.** It passes on unchanged data. It fails naming the split after a record changes, names `manifest` after a manifest edit, and names `assignment` when the stored splits differ from the ones re-derived from the salt.
- **Guards.**
  - The `all` split is refused.
  - A read with an uncommitted log, or while the lock file exists, is refused. A fit read writes both files and logs their hashes.
  - A calibration read without a pre-registration, with one lacking `config_sha256`, or with an uncommitted one, is refused. A second calibration read is refused under any configuration.
  - An export is refused when the audit fails.
  - A lock read is refused for a pre-registration that only mentions the milestone, for a `calibration_read` that is not a completed calibration output, and for another milestone.
  - A lock read that fails before writing is retried; one that fails after writing counts as the read. No temporary file is left.
  - The audit is clean after a legal sequence.
- **Audit.** It catches a broken chain, an unknown status, a rewritten log measured against a git ref, a ref where the log does not exist, an empty log, a manifest committed twice, a rerolled pre-registration, a salt or round that does not re-derive, a beacon that differs from drand (with a stub), and, with `--no-heldout`, any held-out read.
- **Baseline input.** A records file that is not the output of a completed fit read is refused, and so is a requests file that is not the one logged with that read.
- **Scoring.**
  - The request format is correct.
  - The support mapping is right for every verdict class and for not-checkable sentences.
  - A missing score raises.
  - Sentence labels come from overlap, and a punctuation-only overlap does not count.
  - An answer with no checkable sentence ranks lowest.
- **Risk-coverage.**
  - A hand-computed example covers threshold selection, the verdict point, the primary responses from the manifest, the controls, the supported-only curve and the dropped share.
  - The supported-only rule ignores `uncertain` support.
  - Mixed verifier configurations, a report without verifier name or backend, and a primary list that does not cover every group raise.
  - Missing reports raise.
  - The vectorised coverage-at-risk selection matches a per-resample selection on the same bootstrap draws.
  - The stratified AUROC matches a hand value, and the JSON output has no NaN.
- **Stats.**
  - AUROC matches hand values, ties included.
  - Clopper-Pearson for k = 0 equals 1 − δ^(1/n) and matches known values for k > 0.
  - `binomial_cdf` matches exact sums.
  - The cluster bootstrap is reproducible by seed.

The checks to run are `uv run pytest`, `uv run ruff check .` and `uv run mypy lumen_lab`, plus the quality gate from `.github/workflows/eval-gate.yml` with a fresh data directory.

## 10. Risks

- **Label definition mismatch.** RAGTruth marks spans in answers, while Lumen labels sentences. A sentence that contains even a tiny span counts as wholly unsupported. This makes the task harder for the verifier, not easier.
- **Truth and support.** `implicit_true` spans are true but not supported by the passages. Counting them as unsupported is correct for Lumen, and the spec states it.
- **MS MARCO terms.** The data is for non-commercial research. Shipped thresholds fitted on calibration are blocked until owner item O1 is decided, before Phase 7.
- **T9 re-scoped.** RAGTruth QA cannot reach `high` on independent units, so T9 becomes `certified`. A `high` certificate needs a larger human-labelled set (owner item O3).
- **Fit is small** (264 groups). The intervals are wide, and they are reported.
- **Confounding.** Length and generating model predict hallucination in RAGTruth. The controls in §4.9 show how much of an AUROC they explain.
- **NLI training data.** The model card of `cross-encoder/nli-deberta-v3-xsmall` lists SNLI and MultiNLI. Neither contains RAGTruth or MS MARCO answers, but this is the model card's statement, not a check by Lumen.
- **Lock leakage by other means.** The guard is procedural. The devlog states its limit.
- **Pre-freeze profile.** Before the freeze, counts over all of QA were computed to design the loader and the plan: sizes, task and quality counts, the span offset check, label-type counts and merge counts. No verifier ran, and no lock item was read on its own. The devlog lists these counts.
- **Self-reported anchor time.** Commit times are set by the committer. The anchor is only as strong as its external witness: a push to a public remote or an OpenTimestamps proof (owner item).
- **Beacon signature.** The freeze and the audit check `randomness == sha256(signature)` and the round time. They do not verify the BLS signature against the chain's public key; that is left to drand's own tools (owner item).
- **Near-duplicates.** Grouping catches exact normalised questions and exact passages. Paraphrased questions or lightly edited passages can still cross splits. Their rate is not measured (owner item).
- **Runtime.** NLI on about 1,600 fit answers takes tens of minutes on a CPU, so it runs in the background.

## 11. Alternatives considered

- **B1. Reuse `tiers.py`.** Its tiers, its 30% cap, its power-based sizing and its grouping key all differ from G17. Changing it would change the meaning of frozen manifests. A separate module that follows its pattern is smaller.
- **B2. RAGTruth's own train/test split.** Its QA test set has only 150 questions (900 answers). It is public and widely used for training detectors.
- **B3. Add Summary and Data2txt.** These tasks have no question, and the passages are the whole input. Adding them would mix tasks inside one bound.
- **B4. HaluEval, FActScore, ExpertQA.** HaluEval's hallucinations are constructed. FActScore has no retrieval passages. ExpertQA labels at a different granularity.
- **B5. Pool all six responses as the bound unit.** The responses are correlated within a question, so the bound would be anti-conservative (§4.3).

## 12. Ambiguities resolved

- **A1.** "RAGTruth" means its QA subset.
- **A2.** "Grouped by source question" means the union of `source_id`, the normalised question and the hash of each single passage.
- **A3.** "Size by T9" means sizing on independent primary responses, one per group, at c_plan = 0.2. The fallback is `certified`.
- **A4.** "Unread" means the log has no lock `read` entry. `freeze` and `check` hash lock in memory and return only fingerprints, or pass or fail.
- **A5.** "Current verifier" means the default pipeline backend of `lumen verify` at this commit, with its Phase 2 thresholds and margin unchanged.
- **A6.** "Calibration uses dev and fit data only" means Phase 3 computes nothing on calibration. A calibration read in Phases 5–7 needs a committed pre-registration that fixes the verifier configuration hash and the LTT grid and its order.
- **A7.** "Frozen before any score" includes the salt: it is fixed by a public beacon after the commitment, so no one can pick a favourable split.

## 13. Acceptance criteria

1. The pre-registration (with the secret commitment) and its deviation entry naming the beacon round are committed before that round is published, and before the freeze. The manifest and the access log are committed before the commit that adds any fit score.
2. `reference-check` and `reference-audit` pass on the committed state, and CI runs the audit against the freeze commit.
3. The access log has one `freeze`, some `check` entries, and `read` entries for fit only.
4. The fit baseline report covers both NLI and lexical. It has answer AUROC, sentence AUROC, the risk-coverage curve, the verdict point with a primary-response CP bound, coverage at 5% and 1% risk, base rates, unchecked-sentence counts, the length and per-model controls, the supported-only curve, dropped shares and intervals.
5. All tests in §9 pass, ruff and mypy are clean, and the quality gate passes.
6. The ledger has rows for the import, IAA, sizing, T9 re-scope and the fit baseline, each with its label type. CHANGELOG, book and devlog are updated, and owner items are listed with their blockers.
