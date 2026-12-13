# Grounding stage 8, variant B: tighter negative filters and a blind label check

Fixed on 2026-12-13 (file name dated as requested, 2026-12-10), before any item of this variant was built or read. The owner approved this one variant after the program build of `2026-12-08-grounding-s8-finetune.md` failed the 2% check of `2026-12-09-grounding-s8-label-gate.md` (6 of 200 wrong, all negatives). Those files are not edited. No further variant.

## Data

- Same windows, sources and licences: Rust Book and Rust Reference (MIT or Apache-2.0, `c976903`, `8ae7bb4`), rmcp (Apache-2.0 code, CC-BY-4.0 docs, `e569cfb`), English Wikinews (CC BY, dump of 2026-12-01). The windows are those of the positives of the generator run; the Qwen generator writes and checks nothing here.
- Positives and the construction of negatives: the program build of `benchmarks/train/extractive.py`, unchanged. Positives were 100 of 100 clean.
- Base data for training, the model, the measurement and the keep rule: unchanged from `2026-12-08-grounding-s8-finetune.md`.
- No AggreFact data, dev or test, and none of ANLI, WiCE, tasksource, FactCG, MiniCheck or Bespoke data.

## Filters added

Deletion negatives. The removed sentence is compared with what stays:

- `nli`: the highest P(entailment) of the removed sentence over the premises "the whole remaining passage" and each remaining sentence alone, from `cross-encoder/nli-deberta-v3-xsmall` (the shipped verifier's model, fp32);
- `sim`: the highest cosine similarity between the removed sentence and a remaining sentence, `sentence-transformers/all-MiniLM-L6-v2` (Apache-2.0), mean pooling.

A candidate is dropped if `nli >= t_nli` or `sim >= t_sim`.

Both thresholds are fitted only on a pilot set: the deletion items of the two samples already read on 2026-12-09 (seed 0 and seed 1 draws), with the labels recorded then (still supported: seed 0 items 88 and 93; seed 1 items 9, 105, 147, 198; borderline 64, 159, 187 count as still supported). The pair chosen is the one that drops every still-supported pilot item while dropping the fewest others. The check sample below is never used to fit them.

Number swaps. A number is swapped only if it is a stated value. A claim is skipped for swapping if none of its numbers qualifies. A number does not qualify if it is an ordinal, a list marker, preceded by a section or step word, or within six words of relative-time or arithmetic wording (later, earlier, after, before, ago, since, postponed, doubled, tripled, half, twice, times, increased, decreased, rose, fell, more, fewer, total, combined, plus, minus, anniversary); a year is also skipped if the window speaks of a relative year (year later, years ago, next year, previous year, postponed, anniversary); a number must be followed by a unit or noun, or a `%`, or be preceded by a currency sign or be a year; and the swapped claim must not be stated in the window as it stands.

## Label check, blind

- Sample: 200 items drawn with seed 2, stratified as 100 positives, 50 deletion negatives, 50 number swaps, excluding every claim that appears in a sample read on 2026-12-09.
- A separate subagent labels each item from the passage and the claim alone (is every part of the claim supported by the passage, yes or no). It is not told the intended label, the kind, the construction or how many of each there are, and it does not see the pilot.
- An item whose blind label differs from the intended one counts as wrong, unless a second blind subagent, asked under the same conditions, gives the intended label.
- Pass: at most 4 of the 200 wrong (2%).
- This is a model check, not a human check. Human labels remain an owner task.
- If it fails, stage 8 stops and is reported. There is no further redesign and no model is trained.

## If it passes

Fine-tune `cross-encoder/nli-deberta-v3-small` and `-xsmall` on Kaggle with `benchmarks/train/train.py`, export ONNX, quantise to INT8, freeze the `supported` cut on held-out generated windows and MultiNLI validation, score dev once and apply the keep rule of `2026-12-08-grounding-s8-finetune.md` unchanged. A kept model gets its combiner and two-sided thresholds refitted with the command in `benchmarks/aggrefact/README.md`, under the combiner keep rule of `2026-12-09-ship-combiner.md`.
