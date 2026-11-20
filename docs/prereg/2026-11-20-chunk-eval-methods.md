# Pre-registration: other chunking-evaluation scoring rules on the same retrievals (Task 4b)

- Date: 2026-11-20
- Status: registered before the code that computes it exists and before any of its numbers are seen. The retrievals it reads are the ones saved by the chunk-gold study (`docs/prereg/2026-11-20-chunk-gold.md`); their span-gold and chunk-gold scores were not yet computed when this was written.
- Analysis code: `lumen-lab chunk-gold` (the `methods` section of its output), tested on synthetic inputs first.
- Deviations: logged at the end, dated.

## Why

Task 4b asks how Lumen's span gold compares with three published ways of scoring chunked retrieval. Running each project's own pipeline would need downloads and a hosted LLM for question generation, which this run does not have. What can be compared without either is the scoring rule: each rule is applied to the same questions, gold spans and saved retrievals, and the question is whether it ranks the six configurations as Lumen's span recall does.

## Rules compared

All on the top 5 ranked chunks (Chroma reports n = 5; RAGlign and the TrustRAG evaluation package report hit@5). Lengths are counted in characters, not model tokens, because the saved retrievals carry character ranges; Chroma counts tokens.

| Rule | Source | Per question |
| --- | --- | --- |
| Lumen span recall@5 (yardstick) | this repo | share of gold characters inside the top 5 |
| Chroma token recall | Chroma, "Evaluating Chunking Strategies for Retrieval" (2024) | as above; the same definition, listed so the table is complete |
| Chroma token precision | same | gold characters inside the top 5 over all characters of the top 5 |
| Chroma IoU | same | intersection over union of gold characters and top-5 characters |
| RAGlign coverage hit@5 | RAGlign (GitHub, benyounes-sadokaziz) | 1 if one top-5 chunk covers at least half of some gold span, else 0 (τ = 0.5, one of the thresholds its README reports) |
| Chunk-ID hit@5 | the chunk-ID baseline RAGlign contests; the `trustrag-eval` package's Hit@5 per its search listing | 1 if a top-5 chunk equals a gold chunk of the reference index (strict), else 0 |

## Reported

Per corpus and rule: mean per configuration with a 95% bootstrap interval and n; Kendall τ-b against span recall@5 with a 95% bootstrap interval (10,000 resamples, seed 7); pairwise flips against span recall@5 out of 15; and significant flips by the chunk-gold study's rule (span-gold paired permutation, Benjamini-Hochberg q = 0.05 over 15 pairs). Five rules × 3 corpora = 15 comparisons, all descriptive; no verdict rule. Chroma token recall equals the yardstick by definition, so its τ is 1 and it is a check on the code, not a finding.

## What could make it wrong

- These are the scoring rules only, not the projects' question generation, corpora or retrievers. A project's pipeline as a whole could rank differently.
- Characters stand in for tokens; precision and IoU shift a little with code, where tokens per character differ.
- Precision and IoU fall with chunk size by construction, so they disagree with recall for a known reason, not because either is wrong; they answer a different question (how much of the context is gold).
- The `trustrag-eval` page could not be read (the site refused the automated fetch); its Hit@5 rule is taken from a search listing.

## Deviations

- 2026-11-20, before any retrieval on the new corpora: the chunk-gold study added three public corpora (squad-dev, qasper-dev, cuad-test; see its deviation of the same date). The same five rules are applied to them unchanged, so the count is five rules × 6 corpora = 30 comparisons, still descriptive with no verdict rule.
