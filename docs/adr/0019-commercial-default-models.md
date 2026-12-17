# 0019. Commercially licensed default models

Status: proposed (M49, 2026-12-06); the licence choice is the owner's

## Context

The default pipeline runs a cross-encoder on every checked answer: the relevance gate (`verify.relevance_min`, ADR 0017) scores (question, claim) for supported claims with the pipeline's `rerank.model`, and `--rerank` uses the same model to reorder retrieval. That model is `ms-marco-minilm-l6`. Its weights are Apache-2.0, but it was trained on MS MARCO, whose terms allow non-commercial research use only (open item O1, ENTERPRISE_READINESS LIC-1). Until now the only commercial path was to switch the gate off.

## Every model the default pipeline loads

Sources are the upstream model and dataset cards, read on 2026-12-06. A verdict covers the weights' licence and the supervised training data the card names; pretraining corpora are covered below the table.

| Model | Role in `default.yaml` | Licence | Supervised training data and its terms | Commercial verdict |
| --- | --- | --- | --- | --- |
| `bge-small-en-v1.5` (`BAAI/bge-small-en-v1.5`) | embedder, every query and every indexed chunk | MIT; the card says the models "can be used for commercial purposes free of charge" | Not disclosed. The card and the C-Pack paper (arXiv 2309.07597) name no English fine-tuning set and describe 200M English pairs built "with the same method" as the Chinese data, whose labelled part includes mMARCO-Zh. BAAI's own `bge-m3` fine-tuning data and `bge-reranker` README list MS MARCO. Whether `bge-small-en-v1.5` saw MS MARCO cannot be established | not verifiable: replaced below |
| `ms-marco-minilm-l6` (`cross-encoder/ms-marco-MiniLM-L6-v2`) | relevance gate on every checked answer, and `--rerank` | Apache-2.0 | MS MARCO; non-commercial research use only | not commercial: replaced below |
| `nli-deberta-v3-xsmall` (`cross-encoder/nli-deberta-v3-xsmall`) | claim verifier on every answer | Apache-2.0 | SNLI (CC BY-SA 4.0) and MultiNLI (mostly OANC text, which its card describes as freely usable; the fiction section is CC BY 3.0, CC BY-SA 3.0 or US public domain) | commercial use allowed by every data licence; attribution and share-alike apply to the data |
| `nli-deberta-v3-small` (`cross-encoder/nli-deberta-v3-small`) | second-stage verifier, only with `assurance: "high"` | Apache-2.0 | SNLI and MultiNLI, as above | as above |
| `tinyroberta-squad2` (`deepset/tinyroberta-squad2`) | not loaded by `default.yaml`; the default model of `lumen pull` and the optional `verify.reader` | CC-BY-4.0 | SQuAD 2.0 (CC BY-SA 4.0), distilled from `deepset/roberta-base-squad2` and `roberta-large-squad2` on "an augmented version" of SQuAD 2.0 | commercial use allowed by the data licence; credit deepset |

Pretraining corpora. The two DeBERTa-v3 verifiers and the RoBERTa-based reader start from encoders pretrained on large web and book corpora (the DeBERTa-v3 card cites "the 160GB data as DeBERTa V2" without naming it). The cards give no licence for those corpora, as is the case for almost every published encoder; IBM's granite encoders are the exception, pretrained on GneissWeb, which IBM describes as built from commercial-friendly sources. This ADR records the fact and takes no legal position on whether pretraining text carries terms into the weights; the project's policy is under "Decision: pretraining corpora" below (settled by owner policy, M56).

## Relevance cross-encoder candidates

Criteria: a licence that allows commercial use, training data whose terms allow it and are disclosed, int8 ONNX weights of about 150 MB or less, CPU only. Sources are the model cards and the vendors' own posts, read on 2026-12-06; sizes are the int8 ONNX files at the pinned revisions.

| Model | Licence | Training data and its terms | int8 ONNX | Verdict |
| --- | --- | --- | --- | --- |
| `cross-encoder/ms-marco-MiniLM-L6-v2` (current, `ms-marco-minilm-l6`) | Apache-2.0 | MS MARCO; non-commercial research use only | 23 MB (`Xenova`) | not commercial |
| `ibm-granite/granite-embedding-reranker-english-r2` (`granite-reranker-english-r2`) | Apache-2.0 | The card states MS MARCO is not used because of its non-commercial licence; pairs are permissively licensed public data, IBM-internal data and IBM-generated synthetic data, all through IBM's data clearance review; the encoder was pretrained on GneissWeb, which IBM describes as commercial-friendly sources | 151 MB (community conversion `keisuke-miyako/...-onnx-int8`; IBM publishes no ONNX file) | viable |
| `mixedbread-ai/mxbai-rerank-xsmall-v1` (`mxbai-rerank-xsmall-v1`) | Apache-2.0 | Not disclosed. Mixedbread's announcement says real search queries with the top 10 search-engine results, ranked by an LLM; no dataset, search engine or LLM is named, so the terms cannot be checked | 87 MB (official) | licence only; data unverifiable |
| `jinaai/jina-reranker-v1-tiny-en` (`jina-reranker-v1-tiny-en`) | Apache-2.0 | Not disclosed. Distilled from `jina-reranker-v1-base-en` on documents that model ranked; neither post names the documents or the base model's data | 33 MB (official) | licence only; data unverifiable |
| `BAAI/bge-reranker-base` | MIT | BAAI's reranker README lists MS MARCO among its English pairs and mMARCO among its Chinese pairs | none at int8; 1.1 GB fp32 | rejected: data and size |
| `Alibaba-NLP/gte-reranker-modernbert-base` | Apache-2.0 | Follows the GTE recipe, whose fine-tuning data names MS MARCO | 151 MB (official) | rejected: data |

Only `granite-reranker-english-r2` has both a commercial licence and disclosed training data that excludes MS MARCO. The two models with undisclosed data are measured as well, so the owner sees what a less certain licence would buy.

## RAGTruth

The RAGTruth repository is MIT, but its QA passages come from MS MARCO (`benchmarks/reference/ragtruth-qa.json` records both). Every shipped value was traced to its fitting data:

- `verify.relevance_min` was fitted on Lumen's own dev splits (`rust-synth-300`, `rmcp-synth-300`), built from the Rust Book and Rust Reference (MIT OR Apache-2.0) and the rmcp repository (Apache-2.0 code, CC-BY-4.0 docs). RAGTruth plays no part, and the M49 refit below uses the same splits.
- The confidence calibration defaults in `crates/lumen-core/src/abstain.rs` are hand-set; fitted values come from each deployment's own `lumen-lab calibrate`.
- The cascade band `[0.3, 0.9)` behind `assurance: "high"` was chosen on the RAGTruth QA fit split (`benchmarks/cascade/band.json`). It is the one shipped number fitted on MS MARCO passages. It is refitted below on a commercially usable source.

Whether a cut point fitted on non-commercial data carries the data's terms is not settled, and this ADR takes no legal position; the refit below avoids the question.

## Measurement

Dev splits only, under the evaluation freeze: `rust-learner-60` and `rust-synth-300` at generation 1 with the 45 out-of-scope questions, and `rmcp-synth-300` at generation 3; 340 questions, mock LLM. Every read is logged in `benchmarks/splits/*.reads.jsonl`.

**Weights match their checkpoints.** `machine-checks.yml` job `reranker-parity` scores 136 pairs with Lumen's int8 file and with the upstream PyTorch checkpoint (`benchmarks/results/m49-reranker-parity.md`). The granite conversion passes the rule fixed before the run (Spearman 0.993, largest gap 0.020). The current `ms-marco-minilm-l6` file, run as a control, orders the pairs the same way (Spearman 0.999) but moves one score by 0.159.

**Relevance gate** (`benchmarks/results/m49-relevance-replay.md`). One run with the gate off gives every answer and its correctness; one run per model with `relevance_min: 1.01` logs each answer's best relevance score; the gate is then replayed offline. Before any candidate's result was read, the rule was fixed: a candidate's threshold is the largest on a 0.005 grid that withdraws no more correct answers than `ms-marco-minilm-l6` withdraws at its shipped 0.05 (3 of 117). The threshold-free AUROC change uses a 2,000-resample paired bootstrap; the outcome rows are paired per question with Benjamini-Hochberg across all 36 rows.

| Model | Threshold | AUROC change [95%] | Wrong answers withdrawn | Correct answers withdrawn | Shown incorrect | Verdict |
| --- | --- | --- | --- | --- | --- | --- |
| `ms-marco-minilm-l6` | 0.050 (shipped) | baseline | 24 of 130 | 3 of 117 | 106 of 340 | baseline |
| `granite-reranker-english-r2` | 0.825 | +0.001 [-0.042, +0.041] | 36 of 130 | 2 of 117 | 94 of 340 | no significant loss |
| `jina-reranker-v1-tiny-en` | 0.595 | -0.030 [-0.070, +0.010] | 25 of 130 | 3 of 117 | 105 of 340 | no significant loss |
| `mxbai-rerank-xsmall-v1` | 0.030 | -0.062 [-0.108, -0.019] | 8 of 130 | 3 of 117 | 122 of 340 | no significant loss on outcomes; separates worse |

Standalone cost (`lumen lab rerank`, 136 pairs, one pair per call): `ms-marco-minilm-l6` 7.1 ms p50, 12.2 ms p95, 69 MB peak; `granite-reranker-english-r2` 62.3 ms, 105.7 ms, 229 MB; `mxbai-rerank-xsmall-v1` 25.3 ms, 44.7 ms, 248 MB; `jina-reranker-v1-tiny-en` 7.2 ms, 12.8 ms, 88 MB.

**Embedder** (`benchmarks/results/m49-embedder-rust-synth-300.md`, `m49-embedder-rmcp-synth-300.md`). `granite-embedding-small-english-r2` (Apache-2.0, 384 dimensions, CLS pooling, no query prefix; the card states MS MARCO is not used) indexed the same documents with the same chunker as the `bge-small-en-v1.5` index. Hybrid recall at the 2,000-token budget, paired per question:

| Set (dev) | Questions | `bge-small-en-v1.5` | `granite-embedding-small-english-r2` | Change [95%] | Verdict |
| --- | --- | --- | --- | --- | --- |
| `rust-synth-300` | 25 | 0.865 | 0.878 | +0.013 [+0.000, +0.039] | not distinguishable |
| `rmcp-synth-300` | 36 | 0.889 | 0.917 | +0.028 [+0.000, +0.083] | not distinguishable |

**Whole pipeline, real gate** (`benchmarks/results/m49-profiles-rust.md`, `m49-profiles-rmcp.md`). `configs/pipelines/commercial.yaml` (both granite models, `relevance_min` 0.825) against the default before M49 (`bge-small-en-v1.5`, `ms-marco-minilm-l6` at 0.05), each on its own index of the same documents, paired per question with Benjamini-Hochberg:

| Set (dev) | Questions | Change in correct [95%] | Change in shown incorrect [95%] | Engine p50/p95 ms, before → commercial | Server peak RAM, before → commercial |
| --- | --- | --- | --- | --- | --- |
| `rust-learner-60` | 28 | -0.036 [-0.214, +0.107] | +0.036 [-0.107, +0.214] | 32/355 → 113/286 | 452.6 → 585.8 MB (whole rust run) |
| `rust-synth-300` | 68 | -0.015 [-0.074, +0.044] | -0.029 [-0.118, +0.044] | 25/163 → 112/282 | as above |
| `rmcp-synth-300` | 199 | +0.000 [-0.030, +0.030] | -0.015 [-0.060, +0.030] | 28/853 → 104/931 | 459.6 → 621.5 MB |

No outcome changes significantly on any set. Engine time is significantly higher: +108 ms per question on `rust-synth-300` [+69, +172], +108 ms on `rust-learner-60` [+29, +243] and +57 ms on `rmcp-synth-300` [+16, +105], mean of paired differences. The cost is the granite embedder on every query and the larger cross-encoder on every checked answer.

**Cascade band** (`benchmarks/cascade/band-swaps.json`). The band rule of `benchmarks/cascade/band.json` was rerun on the dev half of `claims-swaps-v2` (256 claims, 173 unsupported, constructed labels; sources SQuAD dev (CC BY-SA 4.0), CUAD (CC BY 4.0), Qasper (CC BY 4.0), the Rust Book and Reference, and rmcp). It picks the same band, `[0.3, 0.9)`, so the shipped default stands and now has a fitting source with no MS MARCO text. On these claims the small model already separates slightly better than the large one (AUROC 0.911 against 0.895), so the band's value is in agreement, not gain.

## Decision

Proposed, for the owner to accept or reject:

- `configs/pipelines/default.yaml` loads `granite-embedding-small-english-r2` and `granite-reranker-english-r2`, with `relevance_min` 0.825. Both candidates match the current models within the paired intervals on every dev set, which is the switching rule of the M49 brief. `PipelineConfig::default()` follows.
- `configs/pipelines/commercial.yaml` is the same set of models under a name that stays commercial if the owner later reverts `default.yaml`; a test pins its models.
- `configs/pipelines/m48-default.yaml` keeps the default before M49, so results measured before M49 can be reproduced. It is for non-commercial research use only.
- The verifiers stay: their fine-tuning data allows commercial use. Pretraining corpora are covered by the policy below.
- The cascade band stays at `[0.3, 0.9)`, now fitted on commercially usable data as well.
- `verify.relevance_model` lets a pipeline choose the gate's cross-encoder apart from `rerank.model`; it defaults to `rerank.model`.

## Decision: pretraining corpora

Project policy, set by the owner on 2026-12-07 (M56). It is not legal advice and not a legal opinion.

- Lumen relies on each default model's published licence for its weights.
- It takes no legal position on whether the pretraining corpora behind DeBERTa-v3, RoBERTa or the bge encoder carry terms into the weights.
- Users with strict compliance needs should get their own legal review.

## Consequences

- Answers cost about 60 to 110 ms more engine time and the server 133 to 162 MB more peak RAM on the 5.8 GB laptop.
- Existing indexes keep the embedder they were built with and keep working; a new index of an existing collection is needed to use the new embedder.
- The shipped default was read once on the confirm tier in M56 (claims 78 and 79 in the claims ledger). The older pipeline-dependent figures were taken with `m48-default.yaml` and are labelled so.
- `machine-checks.yml` checks the granite reranker's int8 file against IBM's checkpoint on every run.

## Amendment, 2026-12-17: DeBERTa-v3 base and large

Owner decision D2 of the hardware-tier track (`docs/design/self-learning-hardware-tiers.md`, section 3.2). The decision above and the rows for `nli-deberta-v3-xsmall` and `nli-deberta-v3-small` stand as written. The licence clearance extends to two larger verifiers of the same family, read on 2026-12-17 from the model cards and each model's `config.json`:

| Model | Role | Licence | Supervised training data and its terms | Commercial verdict |
| --- | --- | --- | --- | --- |
| `nli-deberta-v3-base` (`cross-encoder/nli-deberta-v3-base`) | claim verifier of a tier that selects it (12 layers, hidden 768, 184.4M parameters) | Apache-2.0 | SNLI (CC BY-SA 4.0) and MultiNLI, as for xsmall and small | as for xsmall and small: commercial use allowed by every data licence; attribution and share-alike apply to the data |
| `nli-deberta-v3-large` (`cross-encoder/nli-deberta-v3-large`) | claim verifier of a tier that selects it (24 layers, hidden 1,024, 435.1M parameters) | Apache-2.0 | SNLI and MultiNLI, as above | as above |

The backbones (`microsoft/deberta-v3-base` and `-large`) declare MIT. The pretraining-corpora policy above applies unchanged. The clearance is not a change of default: `default.yaml` keeps xsmall (and small for `assurance: "high"`), no release downloads base or large by default, and a deployment gets them only through the hardware-tier layer's choice or its own configuration.
