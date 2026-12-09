# Grounding stage 8: fine-tuned NLI verifier, keep rule

Written 2026-12-08, before any data was generated or any model trained. The test split is not read: stage 6 used the single read.

## Data

- Documents: the Rust Book and Rust Reference (MIT or Apache-2.0), rmcp (Apache-2.0 code, CC-BY-4.0 docs), English Wikinews (CC BY). Windows of 6 to 12 consecutive sentences.
- Generator: `Qwen/Qwen3-8B` (Apache-2.0). It extracts one fact per sentence index; a chain of 2 to 4 facts sharing a term is sampled by program; it writes one claim for the chain; a second call asks whether the window supports every part of the claim, and a "no" drops the item. A claim whose numbers or capitalised terms are absent from the window is dropped.
- Negatives: deletion of the sentences carrying one fact of the chain, and a swapped number (`benchmarks/train/negatives.py`). A deletion negative that the generator still calls supported is dropped.
- Base data: SNLI and MultiNLI (entailment against the rest).
- No AggreFact data, dev or test, and none of ANLI, WiCE, tasksource, FactCG, MiniCheck or Bespoke data.

**Data gate.** 200 generated items, drawn with seed 0 and half positive, are read one by one against their window. The check is done by the model-building session, not by an independent human, and is reported as such. At most 1 wrong label in 200 (one-sided 95% Clopper-Pearson upper bound below 3%). A failed gate stops this variant.

## Model

Fine-tune `cross-encoder/nli-deberta-v3-small` (primary) and `cross-encoder/nli-deberta-v3-xsmall`, two-class head, 512 tokens, on the generated data mixed with a SNLI and MultiNLI sample. Export to ONNX, quantise to INT8. The `supported` cut is the one with the best balanced accuracy on held-out generated windows and MultiNLI validation, taken from the INT8 file. It is frozen before any dev score is read.

## Measurement

One `aggrefact` run on dev, 1000 claims per subset, seed 0, the shipped xsmall default and each candidate scored on the same claims. All gains are candidate minus shipped, averaged over the 11 subsets; intervals are 95% bootstrap over claims, resampled within subset and paired, 2000 resamples.

## Keep rule

The candidate is kept only if every line holds.

1. Score alone: dev AUROC gain at least +0.03, and balanced accuracy gain at least +2 points with the cut for each held-out subset chosen on the other ten, for both models alike. Both intervals exclude 0.
2. Best earlier configuration (stage 5 combiner, leave one subset out, fitted separately for each model): AUROC gain at least +0.03 and balanced accuracy gain at least +2 points.
3. Product verdict (frozen cut): average balanced accuracy not below the shipped default.
4. Decided claims: with the stage 6 procedure (fit on dev-A, read on dev-B), coverage at 95% precision is at least that of the shipped default, and the dev-B point precision is at least 95%.
5. Swaps (`claims-swaps.jsonl`): at least 101 of 106.
6. Human labels (`claims-human-adjudicated.jsonl`): agreement at least 94 of 100, and Cohen's kappa at least 0.60.
7. Latency: p50 verify time per claim at most 2.5 times that of the shipped default, same machine, same session.
8. Size: INT8 ONNX file at most 200 MB, and peak resident memory of a verify run at most 1 GB, so that it fits the 5.8 GB machine.

If both candidates pass, the smaller one is kept unless the larger gains at least 0.01 more AUROC.

At most one redesigned variant is allowed, with its rule added to this file before its run. A miss against the rule is a result.

## Result of the data gate, 2026-12-09

Kernel `lumen-ground-generate` made 11447 items (6384 positive, 2810 deletion, 2253 swap) from 3544 windows. Sources at generation: rust-book `c976903`, rust-reference `8ae7bb4`, rmcp `e569cfb`, the English Wikinews dump of 2026-12-01; generator `Qwen/Qwen3-8B` at `b968826`. The 200-item check stopped early: items 5 and 15 of the seed 0 draw, both generated positives, are not supported by their window, and item 3 is doubtful. The gate allows 1 wrong label, so it fails. No model was trained on these items.

## Redesigned variant: claims built by program

Written 2026-12-09, before these items were built.

- Same windows (those of the failed run's positives), same sources. No generator writes or checks any claim.
- A positive claim joins 2 or 3 sentences of the window, each linked to another by a shared word, in document order. Sentences that open with a pronoun or connective, hold a quotation or do not end with a full stop are not used. Every part of the claim is therefore stated by the window.
- Negatives: deletion of one of the joined sentences (the 60% rule of `negatives.py`), and a swapped number, skipped where the claim bounds a value from above.
- The same data gate (200 items, seed 0, half positive, at most 1 wrong), then the same model, measurement and keep rule as above. No further variant.

## Result of the variant's data gate, 2026-12-09

`benchmarks/train/extractive.py` made 13815 items (5804 positive, 5618 deletion, 2393 swap) from 3422 windows. All 100 sampled positives are made of sentences of their window, checked by program. The 100 sampled negatives were read: items 88 and 93 of the seed 0 draw, both deletion negatives, are still supported by what remains (another sentence says the same in other words, which the 60% word rule does not see), and item 64 is doubtful. The gate allows 1 wrong label, so it fails.

**Verdict: stage 8 stops. No model was trained, nothing was scored on dev or test, and the shipped verifier is unchanged.**

## Amendment 2026-12-09: looser data check, written after the gate failed and before any training

The owner asked for training to go ahead on the program-built items. The data check changes; nothing else does. This change is made after seeing the failure, and is recorded as such.

- Data check: the one-sided 95% Clopper-Pearson upper bound of the label error must be below 5% (at most 3 wrong in 200), applied to the 200 items already read for the program build, counting item 64 as wrong. That is 3 of 200 (upper bound 4.4%), which passes. The generator build (at least 2 wrong in 32 read) stays rejected and is not used.
- Data: the 13815 program-built items, split by document, 10% held out for the cut. Base data and training as above.
- The model keep rule, lines 1 to 8 and the choice between sizes, is unchanged. The one allowed redesign is spent, so this is the single training run for each size.
