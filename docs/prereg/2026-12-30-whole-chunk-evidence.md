# Whole chunks as evidence (E0)

Fixed on 2026-12-30, before any checker was scored this way. Later changes are dated addenda in separate files.

## Question

Does a checker separate supported from unsupported claims better when it reads the whole document in chunks instead of three close sentences? Every trained student so far was measured on three sentences, so a shared limit could come from the evidence and not from the models.

## Data

The dev draw of LLM-AggreFact used for all earlier checkers: 11 subsets, at most 1,000 claims each, seed 0, 9,585 claims. dev-A (60% per subset, seed 0) fits the threshold. dev-B (3,835 claims) decides. No test or lock split is read. dev-B was used for earlier choices about the three-sentence path, which can only help the old side.

## Arms

Both arms use the same INT8 file, the same runner and the same claims.

- **Old, `closest3-gated`:** the product's evidence path in `benchmarks/aggrefact/premises.py`, claim split into sentences, lowest sentence score.
- **New, `whole450`:** the whole claim, not split, against every chunk of the document, highest score. A chunk holds whole sentences up to 450 tokens, less if the claim needs the room, and starts with the last sentence of the chunk before it. A sentence longer than the limit is cut at words. No guard and no verbatim rule.

## Checkers

- `btm-g-base-s0`, our own deberta-v3-base student with weights that may ship. It was trained on short premises.
- `minicheck-roberta-large`, trained by others on document chunks. Research only, never shipped.

## Rule

**Pass:** for both checkers, macro AUROC on dev-B of `whole450` is at least 0.02 above `closest3-gated`. The next step is then to retrain the base student on chunk inputs.

**Fail:** anything else. Better training data then comes before a new input format. If only MiniCheck passes, the result is reported as such and still counts as a fail of this rule.

`benchmarks/aggrefact/chunk_evidence.py` computes the numbers and refuses a run in which a claim has no score. Balanced accuracy, a 95% bootstrap interval of the AUROC gain, time per claim and the floor files are reported and decide nothing. The product does not change on this result.

Each checker gets one scored run of the `aggrefact` workflow. A run that crashes may be repeated with the same settings.
