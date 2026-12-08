# Grounding stage 3: atoms and aggregation on LLM-AggreFact dev

## Rule, fixed before the first measured run

Baseline: the stage 2 code (`6028850`, average BAcc 68.2 in run 47973537721), measured again in the same run.

Atoms: the verifier's sentences, split at `;`, `, and`, `, but`, `, while`, `while`, `, whereas`, `, although`, `, so`, `, which` and before a coordinated predicate. A claim with 2 to 6 atoms is atomised; every other claim keeps the baseline verdict. Each atom is scored by the verifier on the whole document (closest-3 and the gated set-cover premise) and, as a recorded variant, on its own set-cover premise.

Candidate, the only one that decides: noisy-AND over the atom scores, logit P = b0 + b1 min logit p + b2 mean logit p + b3 log m, fitted on dev-A (half of each subset, seed 0), with its cut fitted on dev-A. Min, product, mean and the "with cover" variants are reported and decide nothing.

Measured on dev-B. Go needs all of:

1. M57 keep rule: BAcc gain at least +0.5, or AUROC gain at least +0.005 with no BAcc loss. The BAcc gain is taken against the better of the baseline verdicts and a control that gives the baseline score its own dev-A cut on the atomised claims, so a gain from the threshold alone does not count.
2. p50 below 0.73 s, with an atomised claim costing the sum of its atom calls.
3. Admission: the lower 95% bound of I(Y; noisy_and | baseline score) on dev-B is above 0.005 bits.
4. Swaps: agreement not below the baseline's.

## Result

Not yet measured.
