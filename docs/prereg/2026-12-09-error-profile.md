# Remaining-error profile on dev, and the rule for one no-training try

Fixed on 2026-12-09. Written after a first look at three counts on the stage 5 dev shards (claims with more than one sentence, the supported-recall by document length and the evidence-score quantiles of false rejections), and before any fix was written or measured. Those counts are reproduced by `benchmarks/aggrefact/profile.py` into `benchmarks/results/aggrefact-2026-12-09-error-profile.md`.

## Data

LLM-AggreFact dev, the stage 5 shards (`--max-per-subset 1000 --seed 0`). No test read, no model run, no language model.

## Questions the profile answers

1. Retrieval: does the recall of supported claims fall as the document grows, inside each subset? A mechanism needs a clear fall (mean across subsets of the longest-tercile recall minus the shortest-tercile recall, at most -5 points).
2. Sentence splitting and decomposition: what share of claims, and of false rejections, have more than one sentence, and how much balanced accuracy would be gained if every such claim were decided as well as the single-sentence claims of its subset (oracle bound)?
3. Reasons attached to false rejections and false accepts: how often does a typed guard fire on a supported claim, against an unsupported one?

## Rule for a try

A fix is tried once, and only if all hold:

- the profile shows a bucket whose oracle bound is at least +1.0 point of average balanced accuracy;
- the fix has a mechanism stated before the run and needs no training;
- one pre-registered measurement on the dev shards (a workflow dev run if the product must be re-run) with a keep rule of at least +0.5 points of average balanced accuracy and no subset losing more than 2 points.

No bucket that fails the first line gets a try. At most one redesign per item (retrieval, splitting, decomposition). If no bucket qualifies, that is the result.

## The one try, fixed before it was run

The registered bound qualifies splitting and decomposition. The decomposition item was spent by stage 3 (atoms, stopped), so the try is on splitting.

- Mechanism: a later sentence of a multi-sentence claim often leans on an earlier one (a pronoun, an ellipsis). Read alone it lacks its antecedent and fails, and the claim is rejected because its weakest sentence is. Reading the whole claim as one hypothesis against its set-cover premise keeps the antecedents.
- Fix: for a claim of more than one sentence, the verdict is supported if the product verdict is supported, or if the whole-claim set-cover read (`cover_supported` of the stage 5 probe run, which is the product verdict on the whole claim against its set-cover premise) is supported. Single-sentence claims are unchanged. No training, no new threshold.
- Measurement: the stage 5 dev shards, as they are (the whole-claim read is already in them); no new run.
- Keep: average balanced accuracy over the 11 subsets gains at least +0.5 points against the product verdict and no subset loses more than 2 points. Otherwise the fix is not built.
