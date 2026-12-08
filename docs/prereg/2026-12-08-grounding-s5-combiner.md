# Grounding stage 5: information-gated combiner

Fixed on 2026-12-08, before any combiner was fitted. Source: stage 5 of the grounding plan.

## Data

LLM-AggreFact dev, `--max-per-subset 1000 --seed 0`, one probe run built from the stage 4 head. The test split is not read.

## Candidate inputs and the sign each must have

| input | meaning | sign |
| --- | --- | --- |
| `score` | the product score of the claim | + |
| `novel_number`, `novel_name`, `novel_mass` | stage 1 signals | - |
| `atom_score` | stage 3 minimum atom score | + |
| `cover_score` | stage 2 set-cover score | + |
| `spread` | largest minus smallest evidence score of the claim | - |
| `mean_sentence` | mean sentence score | + |
| `log_sentences` | log of the sentence count | - |
| `flag_number`, `flag_negation`, `flag_entity` | any sentence carries that reason | - |

## Procedure

Leave one subset out: for each of the 11 subsets, everything below uses the other 10 only.

1. Gate: an input other than `score` enters only if the 95% bootstrap lower bound of I(Y; input | score) is above 0.005 bits.
2. L2 logistic regression with classes and subsets weighted equally; the penalty is chosen from 0.001, 0.01, 0.1 and 1 by five-fold cross-validation (log loss).
3. An input whose coefficient has the wrong sign is removed and the model refitted, until all signs hold.
4. Isotonic calibration on the training claims.
5. The decision cut is the one with the highest balanced accuracy on the training claims.

## Metric and decision

- Mean of the 11 held-out AUROCs against the same mean for `score`; held-out balanced accuracy against the product verdict; expected calibration error (10 bins); Fano bound before and after.
- Keep only if the AUROC gain is at least +0.01 and no subset loses more than 2 points of balanced accuracy.
- Otherwise the combiner is not ported, and stage 6 uses the best single signal per side.

## Redesigned variant, fixed on 2026-12-08 after the first result and before it was run

The first design raised held-out AUROC by 0.041 and failed only on balanced accuracy (CNN -2.76): one pooled cut moved verdicts the product already had right. The variant keeps the same model and folds and changes the decision only:

- supported if the combined probability is at least `t_high`, or the product verdict is supported and the probability is at least `t_low` (`t_low` <= `t_high`);
- `t_low` and `t_high` are chosen from the 41 quantiles of the training claims to maximise balanced accuracy on the training claims, subject to no training subset losing more than 1 point against the product verdict.

Same keep rule: AUROC gain at least +0.01 and no held-out subset losing more than 2 points of balanced accuracy. It is chosen with the first result known, on the same dev claims, and is reported as such. No further variant.
