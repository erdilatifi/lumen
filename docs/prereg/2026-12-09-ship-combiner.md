# Ship the stage 5 combiner in the product

Fixed on 2026-12-09, before any product feature was measured or any weight fitted. Follows ADR 0020 ("What shipping needs").

## What is shipped

`crates/lumen-verify/src/combine.rs`: a monotone logistic model over per-sentence signals the product can compute from the request alone, with fitted weights committed as data in `crates/lumen-verify/data/combiner-<backend id>.json`. A backend without a file is unchanged, so the verifier interface does not change and the stage 8 model gets its own file from the same refit command.

Inputs (all per answer sentence, from the sentence's cited passages):

| input | definition | sign |
| --- | --- | --- |
| `score` | the sentence's verifier score, which already includes the gated set-cover read | + |
| `novel_number` | the sentence holds a number that no cited passage holds | - |
| `novel_mass` | idf-weighted share of the sentence's content words (and numbers) absent from the cited passages; the weights are those of the set-cover premise, computed from the cited passages' own sentences | - |

`cover_score` and `atom_score` are not inputs. The ungated cover read costs one more model call per sentence and `score` already carries the gated one; atoms need a second pass. Stage 5's `novel_mass` used idf over a whole benchmark subset and is replaced by the request-local definition, so the stage 5 weights are not reused: everything is refitted on the product definition.

Decision per sentence, with `p` the combined probability:

- verdict `supported` is kept if `p >= t_low`, otherwise it becomes `uncertain` (reason `low_margin`);
- verdict `uncertain`, `unsupported` or `partial` becomes `supported` if `p >= t_high`;
- `contradicted` and exactly quoted sentences are never changed;
- the sentence report carries `probability = p`; `score` is unchanged.

The answer is supported only if every sentence is, as before.

## Data

LLM-AggreFact dev, `--max-per-subset 1000 --seed 0`. No test read. Run 1 is the product at the code commit with the model file absent and the signals emitted (`options.signals`), so verdicts are the product's and the features are the product's. Run 2 is the product with the committed weights.

## Fit

`benchmarks/aggrefact/ship.py fit`, using the stage 5 machinery (`combine.py`): the information gate (lower bound of I(Y; input | score) above 0.005 bits), L2 logistic regression with classes and subsets weighted equally, penalty by five-fold cross-validation, wrong-sign inputs removed. Response rows use the weakest sentence: minimum `score`, maximum of the novelty inputs. `t_low` and `t_high` are chosen from the 41 quantiles of the training sentence probabilities to maximise balanced accuracy on the training claims when applied exactly as the product applies them (per sentence, minimum over sentences), subject to no training subset losing more than 1 point against the product verdict. Leave one subset out for every held-out figure.

## Keep rule

Keep (ship the weights file) only if all hold on the leave-one-subset-out result:

1. mean held-out AUROC gain over `score` at least +0.01;
2. mean held-out balanced accuracy gain over the product verdict at least +0.5 points;
3. no held-out subset loses more than 2 points of balanced accuracy.

Then, on run 2 (weights fitted on all of dev, so in-sample):

4. parity: for every sentence, the probability the product reports is within 1e-4 of the harness recomputation from the emitted features and the committed weights; the verdict agrees on all sentences;
5. product dev balanced accuracy is at least the leave-one-subset-out figure minus 1.0 and at least the run 1 product figure plus 0.5;
6. speed: on the `verify-speed` workflow, head p50 and p95 per request within +10% of base on the `short` and `long` sets, same run.

A miss on 1-3 means the weights file is not committed and the module ships inert. A miss on 4-6 is recorded as such and the weights file is removed from the branch.

## Reported

Product dev average balanced accuracy and AUROC before (run 1) and after (run 2); the gap to the harness figure of stage 5 (70.01 balanced accuracy, 0.778 AUROC), which used another `novel_mass` and a whole-claim `cover_score`; the golden diff of `verify-speed`, explained.
