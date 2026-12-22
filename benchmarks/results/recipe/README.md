# Recipe evolution and H8 (S10)

Preregistration: `docs/prereg/2026-12-16-recipe-h8.md`. Run: `lumen-lab recipe h8` on Linux CI (`recipe-linux.yml`). The committed files come from the review rerun, run 49906284941 at 4b66eb4, 390 s; the first run was 49893148347 (598 s). Both use seeds 0 to 2 for the search and 0 to 4 for the held-out cells. Files: `linux-h8.json` (every fold, winner and cell) and `linux-recipe.json` (the shipped artefact).

## H8: fail

The second generation saved 0 labels against the first: mean 0.0, 95% interval [0.0, 0.0] over 11 subsets and 55 cells.

The comparison cannot separate recipes on this data:

- In all 55 cells the recorded verdicts already meet the target (within 1.0 point of the oracle plateau), so L\* is 0 for both generations. No cell is censored.
- The area under the curve is identical in all 55 cells (difference 0.0).
- In the committed dev shards no claim the checker called supported scores below 0.55, so a cut between 0.5 and 0.55 changes no verdict. The `l1` arm can only tighten (the loosening path is closed, design 5.8).

In the first run the fold winners and domain elites were choices among ties, picked by Thresholdout noise (see the review rerun below). After the fix every winner and every elite is the shipped recipe.

The preregistration allows no rerun for a degenerate metric, and none was made for that reason. One rerun was made for a code defect, as recorded below.

## The artefact

`linux-recipe.json` records `"h8": "fail"`; its knobs and every domain entry are the shipped recipe. Staged in a deployment it shadows and is then refused at gate G4, so the shipped recipe stays. `the_shipped_artefact_is_refused_because_h8_failed` in `crates/lumen-store/src/artefacts/recipes/tests.rs` checks that with this file.

## Memory

Peak resident size per process in the rerun: Python 65 MB, `lumen` 65 MB, against the 2.0 GB limit (first run: 66 MB each).

## Review rerun

Written before the rerun. The S10 review found a code defect in selection, so under the prereg's stopping rule the whole H8 run is repeated once with nothing else changed: same seeds, population, generations, Thresholdout constants, slices and folds.

- **The defect.** A guard compared the Thresholdout answer for a candidate with the Thresholdout answer it had kept for the elite, each read on its own. On a tie the two answers differ only by their Laplace noise, so the noise chose the elite. In run 49893148347 every recipe tied on training fitness, and 7 of the 11 fold winners still differed from the shipped recipe. That is the same fault the S5 review fixed in G2 (unpaired reads).
- **The fix.** A guard now keeps its elite unless the candidate is strictly better on training fitness (labels-to-target, then area), and then asks Thresholdout once for the paired change, candidate minus elite, on that measure. It replaces the elite only if the answer is below 0. A tie spends no holdout query. `test_ties_and_holdout_contradictions_keep_the_shipped_recipe` fails on the old code and passes on the new.

## Why the recipes tie: the learner has no headroom

`lumen-lab recipe headroom` (`headroom.json`, split seed 0, the same dev shards) asks how far any acceptance cut could move eval BAcc, which bounds what any recipe can gain through the `l1` arm. It takes every claim of a subset's stream and sim-holdout slices with its true label, far more than the 200-label cap and with no labeller noise, and picks the cut with the best BAcc there (ties go to the lower cut). It then reads eval BAcc at that cut.

- That cut beats the recorded verdicts by more than the 1.0-point margin on 1 of 11 subsets (TofuEval-MediaS, +1.08). It is worse on TofuEval-MeetB (-1.08) and Wice (-11.8) and moves nothing on 7.
- Even the best cut chosen on the eval slice itself, which no learner can know, beats the recorded verdicts by more than 1.0 point on only 4 of 11 subsets.
- The lowest score of a claim the checker called supported is 0.5503, so a cut below 0.55 changes no verdict, and the loosening path is closed (design 5.8).

So the ties are not a coarse metric or a wrong target. With perfect labels and far more than 200 of them, a single tightening cut per collection cannot reliably beat the shipped verdicts on these dev shards, and the oracle arm, which defines the target, cannot either. Every recipe meets the target before its first label because there is nothing left for this learner to gain. This is a ceiling of the L1 learner on this data. A recipe comparison that can pass needs a learner that can move verdicts by more than the margin, such as the S7 adapter (L3), and that needs a new dated preregistration.

### Rerun result

Run 49906284941 at 4b66eb4, with nothing changed but the fix. H8 still fails: mean labels saved 0.0, 95% interval [0.0, 0.0], 55 cells, all met before any label, none censored, area difference 0.0. Every fold winner (11 folds and the shipping search) and every domain elite is the shipped recipe (κ 10, τ 0.95, re-review 0.2, η 0.005, audit 0.02), and no guard spent a holdout query, because no candidate beat the shipped recipe on training fitness. The same job recomputed `headroom.json` and it matched the committed file byte for byte.

## Gate G-R1, headroom of the adapter score: fail

Preregistration: `docs/prereg/2026-12-22-recipe-headroom-6b.md`. `lumen-lab recipe gate` reads the item file of the Stage 7b scored run 50932636902 (`benchmarks/results/learnsim/linux-s7b/items.jsonl`, hypothesis `h2`) and writes `gate-6b.json`. It reads no model and draws no seed. The script was committed at 0859290 before the one computation.

One acceptance cut on the trained head's score, fitted with the true labels of one half of a subset's eval claims, is read on the other half. The gain is BAcc at that cut minus BAcc of the recorded verdicts, in points, as the mean of the two folds and then of seeds 0 to 4. The bar is a gain above 1.0 point in at least 3 of 11 subsets.

**0 of 11 subsets are above the margin, so the gate fails.** No subset has a gain above zero.

| Subset | Gain | Hindsight gain |
|---|---|---|
| AggreFact-CNN | -2.85 | +1.03 |
| AggreFact-XSum | -1.49 | +0.48 |
| ClaimVerify | -0.36 | +0.01 |
| ExpertQA | -0.73 | +1.93 |
| FactCheck-GPT | -0.49 | 0.00 |
| Lfqa | -0.46 | +0.06 |
| RAGTruth | -0.83 | +0.12 |
| Reveal | -1.67 | 0.00 |
| TofuEval-MediaS | -0.87 | +0.78 |
| TofuEval-MeetB | -0.76 | +0.67 |
| Wice | 0.00 | +0.19 |

The hindsight gain is the best cut chosen on the eval claims themselves, which no learner can know. It has no bar. It is above 1.0 point in 2 of 11 subsets.

What the fail means: a single cut on the adapter score, fitted with true labels, does not move verdicts past the margin on enough subsets. By the preregistered rule, the recipe-search loss is final for this data, and neither an H8-L3 run nor a search redesign is started. It is a decision rule, not a proof that no recipe could pass.

The gate has low power, so a true gain could be missed. Each fold fits its cut on about half of a subset's eval claims (34 to 100), so the fitted cut is noisy. The gate's own power was not computed. For scale, the Stage 7b preregistration puts H2's power for a true 1.0-point gain near 0.10 (estimate).
