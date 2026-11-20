# Pre-registration: does chunk-ID gold mis-rank chunker and embedder configurations?

- Date: 2026-11-20
- Status: registered before the analysis command exists and before any retrieval for this study is run.
- Analysis code: `lumen-lab chunk-gold` (`python/lumen_lab/chunkgold.py`), written and tested on synthetic inputs before the run.
- Deviations: logged at the end of this file, dated, with the reason. Nothing above the deviations section changes after this commit.

## Why

Lumen scores retrieval against gold character spans, so configurations that cut documents differently are scored on the same ground truth (PLAN.md, M2). The common alternative labels the chunks of one reference index as gold and scores every configuration against those chunk IDs. Lumen's docs say this mis-ranks configurations. That claim has not been measured. This study counts how often it happens on the local corpora.

Prior art: chunk-free and token-level evaluation of chunking is not new. Chroma's chunking evaluation scores retrieved tokens against highlighted reference excerpts, and other work evaluates retrieval at the passage or span level. This study makes no novelty claim; it checks one statement in Lumen's own docs.

## Corpora and questions

Only local data is used; the download of public span datasets was not approved. Three corpora are available, not the five asked for. The shortfall is reported in the results, not hidden.

| Corpus | Questions (answerable only, `scored` filter) | Label type |
| --- | --- | --- |
| rust-book | `rust-template-300` cases in eval split `train` or `dev`, `rust-synth-300` tier `dev` of split g1, `rust-real-60` all | constructed (template), synthetic-retrieval-labelled, human-labelled |
| rust-reference | as rust-book | as rust-book |
| rmcp | `rmcp-synth-300` tier `dev` of split g4 | synthetic-retrieval-labelled |

A case belongs to the corpus of the document of its first gold span. Confirm and sealed tiers are not read. The `test` eval split of `rust-template-300` is not read. Per-corpus counts are reported; where a corpus has fewer than 150 questions this is stated next to its numbers.

## Configurations

All hybrid retrieval (dense plus BM25, no rerank), `k = 20`, context budget 2,000 tokens, the lab defaults (`runner.request_options`).

| Corpus | Configurations |
| --- | --- |
| rust-book, rust-reference (collection `rust`) | recursive-256 bge-small; recursive-256 + context headers bge-small (default); fixed-256 bge-small; recursive-512 bge-small; semantic-256 bge-small; recursive-256 bge-base |
| rmcp | code-256 bge-small; code-256 + context headers bge-small (default); recursive-256 + context headers bge-small; fixed-256 bge-small; recursive-512 bge-small; semantic-256 bge-small |

That is 6 configurations and 15 pairs per corpus. The three rmcp variants fixed-256, recursive-512 and semantic are built for this study with `lumen ingest --pipeline`; nothing else about the collection changes.

## Gold and metrics

**Span gold (Lumen).** The gold character spans. Per case and configuration: `recall_at_budget` (share of gold characters inside the budgeted context), `recall_at_5` (share of gold characters inside the top 5 ranked chunks), `mrr` (first ranked chunk that overlaps a gold span).

**Chunk-ID gold (the alternative).** Gold chunks are the chunks of a reference index that overlap any gold span by at least one character. Two ways of matching a retrieved chunk to gold, both in common use:

- `strict`: a retrieved chunk is gold only if its document and character range equal a gold chunk's, which is what chunk-ID equality means when the configuration shares the reference's chunker and what exact-text matching gives otherwise;
- `overlap`: a retrieved chunk hits every gold chunk whose range it overlaps.

Per case and configuration: `recall_at_budget` (share of gold chunks hit by the budgeted context), `recall_at_5` (share hit by the top 5) and `mrr` (first ranked chunk that hits a gold chunk).

**Primary comparison.** Per corpus: the ranking of the 6 configurations by mean span-gold `recall_at_budget` against their ranking by mean chunk-gold `recall_at_budget`, `overlap` matching, reference = the collection's default index. The cutoff is the same budgeted context on both sides, so the gold type is the only thing that differs.

**Reported per comparison.**

- Kendall τ-b between the two rankings, with a 95% bootstrap interval from resampling questions (10,000 resamples, seed 7, both rankings recomputed on each resample).
- Pairwise flips: the pairs of configurations, out of 15, whose order differs.
- Significant flips: flips where the span-gold paired difference is significant after Benjamini-Hochberg at q = 0.05 over the 15 pairs (paired permutation test, `stats.permutation`). A flip on a pair that span gold cannot separate is noise, not a mis-ranking, and is counted separately.
- Mean scores per configuration under both golds with 95% bootstrap intervals and n.

**Secondary comparisons**, each reported in full and counted in the variant total: `strict` matching; each of the 6 configurations as the reference; the `recall_at_5` and `mrr` metrics. Significant-flip counts in secondaries use the same BH rule within each comparison.

## Hypotheses and decision rule

- H1 (`strict`): configurations whose chunk boundaries differ from the reference score near zero, so strict chunk-ID gold puts every configuration with the reference's chunker on top regardless of retrieval quality.
- H2 (`overlap`): one long chunk hits several short gold chunks, so chunk gold rewards longer chunks (recursive-512) relative to span gold.

Per corpus, for the primary comparison:

- **Supported**: at least one significant flip.
- **Not supported**: no significant flip and the lower end of the τ interval at or above 0.6.
- **Inconclusive**: anything else.

The overall claim "chunk-ID gold mis-ranks configurations" is reported as supported only on the corpora where it is supported, with the label type of their questions. Secondaries are descriptive and do not change the verdict.

## Variants

Primary: 1 per corpus, 3 in total. Secondary per corpus: 2 matchings × 6 references × 3 metrics − 1 primary = 35; 105 in total. All are written to the results file.

## Provenance

The results file records the git SHA, the lumen binary, index ids and their chunker and embedder, eval set and split names, tiers read, case ids per corpus, seed, date, and the label type of every question group. Raw ranked hits and context ranges per case and configuration are kept in `python/runs/chunk-gold/` so every number can be recomputed offline.

## What could make the results wrong

- Three corpora, two of them from one collection that shares one index set; a result on them is not a general result.
- Most questions were written from a gold span by a template or a model, so they lean towards answers that sit in one place; real questions spread over more text. `rust-real-60` is the only human set and is small.
- Span gold is itself the yardstick here. If a gold span is too narrow or wrong, both golds inherit the error, but they inherit it differently, and some flips may come from bad spans rather than from chunk gold. Task 4c checks the spans against human labels; until it is done the flips are not attributed to one cause.
- `overlap` matching is one of several ways people map chunks across chunkers; a stricter threshold (for example half the gold chunk) would sit between `strict` and `overlap`.

## Deviations

- 2026-11-20, before any retrieval: the `rust` collection's `default_index_id` points to an index with a fine-tuned embedder (`bge-small-lumen-adapted`) left by an earlier tuning study, not to the recursive-256 + context headers bge-small index that the configuration table above names as the default. The reference for the primary comparison is the index the table names (`01a1daa05cf375619ad0ef8b0877955a`), because the six configurations were chosen as one chunker and embedder family and the fine-tuned index is not one of them. The fine-tuned index is not scored. For `rmcp` the collection default and the table agree (code-256 + context headers).

- 2026-11-20, before any retrieval on these corpora: the owner approved downloading three public span datasets, so three corpora are added and the study now has six (rust-book, rust-reference, rmcp, squad-dev, qasper-dev, cuad-test). The sentence "the download of public span datasets was not approved" above no longer holds. No LLM is used at any step.

  | Corpus | Source (official, SHA-256 pinned in `python/lumen_lab/public_sets.py`) | Licence | Documents | Questions | Gold | Label type |
  | --- | --- | --- | --- | --- | --- | --- |
  | squad-dev | SQuAD v1.1 `dev-v1.1.json` (`95aa6a52…66972c9`) | CC BY-SA 4.0 | one per Wikipedia article, paragraphs joined by a blank line | 200 sampled with seed 7 from all dev questions | first crowd answer span | human-labelled |
  | qasper-dev | QASPER v0.3 `qasper-train-dev-v0.3.tgz`, dev file (`a28fdf96…91bdb5a`) | CC BY 4.0 | one per paper: title, abstract, section names and paragraphs | papers shuffled with seed 7 and added until at least 200 questions | evidence paragraphs of the first annotator; unanswerable, figure and table evidence skipped | human-labelled |
  | cuad-test | CUAD v1 `data.zip`, `test.json` (`f8161d18…5b999a`) | CC BY 4.0 | one per contract | contracts shuffled with seed 7 and added until at least 200 questions; impossible questions skipped | all distinct annotated clause spans | human-labelled spans; questions constructed (category template with the contract title added) |

  Documents over 1 MB are left out, because `lumen ingest` skips them. Each gold span is mapped to its ingested document by its text, at the occurrence nearest the original offset; a case whose gold text is not found is dropped, and the dropped count is reported with the results. Cases are stored as eval sets `<corpus>-200`, split `dev`, review `pending`.

  Configurations for each new corpus are the six prose configurations used for `rust`: recursive-256, recursive-256 + context headers (default and reference), fixed-256, recursive-512, semantic-256 (all bge-small) and recursive-256 bge-base. Everything else in this file (metrics, test, correction, decision rule) applies unchanged. Six corpora give 6 × 15 pairs for the flip counts and BH correction runs within each corpus as before.

  Known biases, reported next to the numbers: SQuAD questions reuse the passage's wording, which favours lexical retrieval; CUAD labels are clause spans, not answers to questions, and its questions are templates; QASPER gold is whole evidence paragraphs from one annotator.
