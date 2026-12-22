# Corpus certificate

Fixed on 2026-12-22, before the corpus certificate was built and before any run below. Later changes are dated addenda in separate files. There is one scored run.

## Question

On a real corpus with a real retriever and checker, does the certificate keep its error limit, and does it certify often enough to be of use?

## Data

`tals/vitaminc` at `be6febb761b0b2807687e61e0b5282e459df2fa0`, CC BY-SA 3.0, file `dev.jsonl` only. Files named `test` are never opened. The dev split has been scored before in this repository, so this is not an unseen set.

The corpus holds one evidence passage per page. Pages are drawn with `random.Random(20261222)`. For half of them the passage kept is one that refutes a claim of that page, and that claim counts as contradicted by the corpus. For the other half the passage kept supports a claim of that page, and that claim counts as not contradicted. One claim per page. The truth is by construction: a passage of another page could also contradict a claim, which counts against the certificate.

Then 8% of the claims are contradicted ones and 92% are not: surplus contradicted claims are dropped after the corpus is built, and their passages stay in it.

Claims are split by page into pilot (500), calibration (1,500) and test (the rest, at least 1,000). If the data cannot fill these numbers, the run does not count.

## Scoring

The default embedder scores every passage for every claim. The default checker reads in score order, at most 50 passages, and flags a passage when its contradiction verdict is the product's "contradicted" verdict. Both at the commit that adds the runner. No model is fitted on the test claims.

The certificate is `Plan::certified()` (5%, 95%). The reviewer control tiers are given 100 controls each with no miss, because the truth is by construction. The pilot fits the model and the grid as in `lumen_stats::corpus`.

## Rules

All must hold.

1. A threshold is certified.
2. Among test claims certified at that threshold, the share that is contradicted has a 95% Clopper-Pearson upper bound of at most 0.07.
3. At least 30% of the test claims that are not contradicted are certified.

Reported, not judged: the share of contradicted claims among all test claims and among test claims with no flag after 50 reads, and the reads per claim. The base rate is 8%, above the 5% limit, so rule 1 cannot be met by releasing everything.

## What a pass would not show

That the same holds where contradictions are not of VitaminC's kind, where the corpus is much larger, or where the truth has to come from reviewers.
