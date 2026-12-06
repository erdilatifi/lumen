# Scoring chunked retrieval: Lumen next to Chroma, RAGlign and chunk-ID hit@5

Date: 2026-11-21. Results: [`benchmarks/results/chunk-gold.md`](../../benchmarks/results/chunk-gold.md). Pre-registrations: [`docs/prereg/2026-11-20-chunk-gold.md`](../prereg/2026-11-20-chunk-gold.md) and [`docs/prereg/2026-11-20-chunk-eval-methods.md`](../prereg/2026-11-20-chunk-eval-methods.md).

## What was compared

Only the scoring rules were compared, not each project's pipeline. Each rule was applied to the same questions, gold spans and saved top-5 retrievals: 6 corpora, 6 chunker or embedder configurations, and 130 to 210 dev questions per corpus. Lengths are counted in characters. Each rule's ranking of the six configurations was compared with Lumen's span recall@5, using Kendall τ-b with a 95% bootstrap interval, flips out of 15 pairs, and significant flips (paired permutation, Benjamini-Hochberg q = 0.05).

| Rule | Source | What it scores |
| --- | --- | --- |
| Lumen span recall | this repository | share of gold characters inside the top 5 |
| Chroma token recall, precision, IoU | Chroma technical report "Evaluating Chunking Strategies for Retrieval" (2024): token-level gold, 5 corpora, 472 queries | recall is the same quantity as Lumen's; precision and IoU divide by the retrieved length |
| RAGlign coverage hit@5 | RAGlign (GitHub): character-span gold, about 40 questions per corpus, 30 configurations | 1 if one top-5 chunk covers at least half of a gold span |
| Chunk-ID hit@5 | the baseline that RAGlign argues against; the Hit@5 of the `trustrag-eval` package, taken from its search listing | 1 if a top-5 chunk is a gold chunk of the reference index |

TrustRAG the paper is about corpus poisoning, not chunk scoring. Only the Hit@5 of its evaluation package is relevant here.

## Results

| Rule | τ against span recall@5, range over 6 corpora | Corpora with a significant flip |
| --- | --- | --- |
| Chroma token recall | 1.00 on every corpus | 0 (identical by definition; a check on the code) |
| RAGlign coverage hit@5 | 0.73 to 1.00 | 0 |
| Chunk-ID hit@5, strict id equality | −0.36 to 0.60 | 4 (rust-book 2, rmcp 6, qasper-dev 5, cuad-test 4) |
| Chroma precision | −0.60 to 0.15 | 4 |
| Chroma IoU | −0.47 to 0.15 | 4 |

The primary chunk-gold study uses the common workaround: a retrieved chunk counts if it overlaps a gold chunk's character range. It gives τ between 0.33 and 0.97 and 21 flips in all. Only one corpus has significant flips: rmcp, with 2 (synthetic-retrieval-labelled questions). By the pre-registered rule that verdict is **supported** for rmcp and **inconclusive** for the other five corpora.

## Reading

- Strict chunk-ID gold cannot score a chunker other than the reference one. Fixed-256, recursive-512 and semantic-256 score near 0 on every corpus, whatever they retrieve. This follows from the definition, as RAGlign reports, and it is the source of every chunk-ID flip.
- With overlap matching, chunk-ID gold mostly keeps the order. On these corpora it changed a significant ordering only on code (rmcp).
- Precision and IoU disagree with recall for a known reason: larger chunks dilute them. They answer a different question (how much of the context is gold), not the same one worse.

## Where Lumen adds nothing

- **Span gold is prior art.** Chroma scores against token spans and RAGlign against character spans. Lumen's span recall is Chroma's token recall counted in characters.
- **Ranking chunkers.** RAGlign's coverage hit@5 put the six configurations in the same order as Lumen's span recall on all six corpora, with no significant flip. For choosing a chunker, its rule is enough.
- **Showing that chunk-ID gold breaks across chunkers.** RAGlign already showed this, with a larger effect size (hit@5 inflated by 0.57–0.74). The results here reproduce the direction; they are not a new finding.

What Lumen does differently is engineering, not a scoring method: the same character-span gold is used to score retrieval, to cite answers, and to re-anchor citations when documents change, all in one binary. None of the results above test that.

## What could be wrong

- Only the scoring rules were compared. Each project's own question generation, corpora and retriever could rank configurations differently.
- Characters stand in for tokens. This shifts precision and IoU a little on code.
- The `trustrag-eval` Hit@5 rule is taken from a search listing because its page refused the automated fetch.
- Rust and rmcp questions are synthetic-retrieval-labelled: written by an LLM from one passage. SQuAD questions reuse the passage wording. CUAD labels are clause spans for a category, not answers. QASPER gold is evidence paragraphs, and span gold separates no pair of configurations there, so its flips carry little weight.
- rust-reference has 130 dev questions, fewer than the 150 the protocol asked for.
- The reference index for chunk gold is the default configuration of each corpus. A different reference would move the strict chunk-ID scores to other configurations.
