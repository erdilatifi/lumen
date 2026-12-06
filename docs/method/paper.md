# Sentence-level evidence checks for retrieval-augmented answers: method and results

This write-up describes what Lumen checks, how it was evaluated, and what the evaluation found. Every results table below is regenerated from committed result files by `lumen-lab method-tables`; a test fails when a table here differs from the regenerated one. Every number carries its label type. The [claims ledger](../claims-ledger.md) is the index of record: where this text and the ledger differ, the ledger wins.

## 1. Problem

A retrieval-augmented answer is written from passages. A reader cannot tell from the answer alone which sentences the passages back and which the model added. Lumen splits an answer into sentences, checks each sentence against the passages, and gives each one a verdict (`supported`, `partial`, `unsupported`, `contradicted` or `uncertain`) with the passage span that backs it. When the evidence is weak, it abstains instead of answering.

The question this write-up answers is narrow: how well do those verdicts agree with people, and what error rate can be bounded for the answers Lumen releases.

## 2. System

- **Verifier.** A natural-language-inference model scores each sentence against each passage. The default is `nli-deberta-v3-xsmall`, int8.
- **Guards.** Deterministic checks for numbers and named entities override a `supported` score when the sentence states a number or name the passage does not.
- **Assurance presets.** `standard` runs the verifier. `high` re-scores sentences in an uncertain band with `nli-deberta-v3-small`. `exact` accepts only verbatim quotes under context rules, with no model.
- **Certificates.** `lumen certify` runs Learn-then-Test over a calibration split and stores a threshold with a Clopper-Pearson bound on the error rate of released answers. A certificate is refused when no threshold meets the target.

The four ways to run the check (command line, OpenAI proxy, Python, GitHub Action) share the verifier and the report format; see [Paths](../book/src/paths/index.md).

## 3. Evaluation protocol

### Label types

Each result is tagged with how its labels were made:

| Label type | Meaning |
|---|---|
| human-labelled | People judged each item for this project |
| external human-labelled | People judged each item for a public dataset (RAGTruth) |
| model-judged | A language model judged each item |
| constructed | Items were built so the right answer is known by construction |
| synthetic-retrieval-labelled | The right passage is the one an item was generated from |
| measured | A run on a machine, with no labels |

Results of different label types are not pooled.

### Pre-registration

Each target was written down before the data that tests it was read, in `docs/prereg/`: for example [the citation audit](../prereg/2026-11-20-citation-audit.md), [exact-assurance context errors (T10)](../prereg/2026-11-23-exact-context.md) and [the reference run (T9)](../prereg/2026-11-29-reference-run.md). A missed target is reported as missed. Analyses chosen after seeing the data are labelled exploratory.

### Frozen splits

The RAGTruth QA data is split by question group into fit, calibration and lock splits, with hashes committed before any verifier score was read ([pre-registration](../prereg/2026-11-23-ragtruth-reference.md)). Fit is used for model choice, calibration for thresholds. The lock split was read once, for T9, and is not read again; the scripts behind this write-up read only committed counts from that run.

### The ledger

Every public number is a row in the [claims ledger](../claims-ledger.md) with its source file, label type and status. Corrections change the row and say when.

## 4. Results

### 4.1 Verifier backends on the RAGTruth fit sample

<!-- table:backends -->
| Backend | Sentence AUROC [95% cluster bootstrap] | AURC [95%] | Guard false fires on supported, Wilson 95% |
| --- | --- | --- | --- |
| nli-deberta-v3-xsmall | 0.720 [0.679, 0.768] | 0.031 [0.018, 0.048] | 5 of 1,163, 0.4% [0.2%, 1.0%] |
| nli-deberta-v3-small | 0.745 [0.699, 0.793] | 0.028 [0.015, 0.045] | 5 of 1,163, 0.4% [0.2%, 1.0%] |
| lexical | 0.708 [0.636, 0.766] | 0.032 [0.022, 0.045] | not run |

Label type: human-labelled (RAGTruth annotators), fit split, registered sample; 1,265 sentences, 94 unsupported, 33 clusters. AUROC and AURC intervals are stored, not recomputed: they need per-sentence scores.
<!-- /table -->

The `small` backend ranks better than `xsmall`, but its paired AUROC gain interval includes zero, and it is slower; `xsmall` stays the default ([claim 38](../claims-ledger.md#claim-38)).

### 4.2 Certification on the lock split (T9)

<!-- table:certification -->
| Preset | alpha | delta | Released | Errors | Clopper-Pearson upper | Upper within alpha |
| --- | --- | --- | --- | --- | --- | --- |
| certified | 5.0% | 5.0% | 50 of 360 | 1 | 0.0914 | no |
| high | 1.0% | 1.0% | 50 of 360 | 1 | 0.1255 | no |

Label type: human (RAGTruth annotators). Recomputed from the committed counts only.
<!-- /table -->

T9 was missed: with one error in the released answers, the upper bound is above the 5% target ([claim 58](../claims-ledger.md#claim-58)). The `high` row is descriptive only ([claim 59](../claims-ledger.md#claim-59)). The `high` assurance cascade was also not certifiable on calibration ([claim 53](../claims-ledger.md#claim-53)).

### 4.3 Exact assurance: context errors in released quotes (T10)

<!-- table:exact-context -->
| Set | Label type | Items | Context errors released | Rate | One-sided 95% upper | T10 |
| --- | --- | --- | --- | --- | --- | --- |
| constructed | constructed | 198 | 13 of 70 | 18.6% | 27.9% | missed |
| natural | external human-labelled | 142 | 1 of 45 | 2.2% | 10.1% | inconclusive |
<!-- /table -->

On the constructed set T10 was missed ([claim 29](../claims-ledger.md#claim-29)). The constructed set was built with half its items as errors, so its rate depends on that prevalence. The natural set has too few errors to test the target.

### 4.4 Citation audit

<!-- table:citation-audit -->
| Stratum | Agree | Rate | Wilson 95% |
| --- | --- | --- | --- |
| T0 | 361 / 361 | 100.0% | [98.9%, 100.0%] |
| T1 intact | 197 / 197 | 100.0% | [98.1%, 100.0%] |
| T1 moved | 1,899 / 1,899 | 100.0% | [99.8%, 100.0%] |
| T4 | 54 / 54 | 100.0% | [93.4%, 100.0%] |
| all | 2,511 / 2,511 | 100.0% | [99.8%, 100.0%] |

Label type: constructed (T0, T1, T4); T2 and T3 counted only, human labels pending.
<!-- /table -->

Only the strata with known answers are scored; the moved-and-changed strata are counted but wait for human labels ([claim 11](../claims-ledger.md#claim-11)).

## 5. Threats to validity

- **One dataset.** The human-labelled verifier and certification results come from RAGTruth QA. Other domains and answer styles may behave differently.
- **Small released sets.** Certification bounds are driven by how many answers are released. With 360 answers, the 1% level cannot be met even with no errors.
- **Constructed items.** Constructed sets test known failure kinds, not their frequency in real answers. Their rates are not error rates in use.
- **One labeller.** The project's own human labels came from one person ([claim 4](../claims-ledger.md#claim-4)).
- **Stored intervals.** AUROC and AURC intervals come from a cluster bootstrap over per-sentence scores. They are copied from the committed report, not recomputed here.
- **Model drift.** Results hold for the pinned model files and thresholds named in each result file.

## 6. Reproducing the tables

From `python/`:

```
uv sync
uv run lumen-lab method-tables
uv run lumen-lab method-tables --check ../docs/method/paper.md
```

The first command prints the four tables from these committed files:

| Table | Source |
|---|---|
| Verifier backends | `benchmarks/bakeoff-v2/report.json` |
| Certification | `benchmarks/reference/t9.json` (counts only) |
| Exact assurance | `benchmarks/results/exact-context.json` |
| Citation audit | `benchmarks/results/m25-citation-audit.json` |

Proportions and their Clopper-Pearson and Wilson bounds are recomputed from the counts with `lumen_lab.stats`; the command stops with an error when a recomputed value differs from the stored one by more than 1e-4. No step reads a held-out or lock split or runs a model.
