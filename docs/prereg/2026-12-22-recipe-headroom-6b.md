# Preregistration: Stage 6b, recipe headroom (recorded losses and one gate)

Written on 2026-12-22, before the Stage 7b full-input run (`2026-12-21-stage-7b-full-inputs.md`, PR #101) has produced any score. It adds to `2026-12-21-drift-recipe.md`, `2026-12-16-recipe-h8.md` and `2026-12-17-recipe-h8-l3.md`; those files and their results stay as they are.

## Question

Can other shards, or a redesigned learner and search, show a real gain from recipe search, and what is the smallest test that answers it?

## Recorded results and their causes

**L1 on the dev shards: no headroom (measured, run 49906284941, `benchmarks/results/recipe/headroom.json`).** With every stream and sim-holdout label of a subset, no noise and no 200-label cap, the best single acceptance cut beats the recorded verdicts by more than 1.0 point on eval in 1 of 11 subsets (TofuEval-MediaS, +1.08). A cut chosen on eval itself does so in 4 of 11. The lowest score of a claim the checker called supported is 0.5503, so a cut below it changes nothing, and the loosening path is closed by design 5.8. Cause: L1 can only tighten one cut per collection, and on this data that cut cannot move verdicts past the margin. Every recipe meets the target before its first label, so recipes tie. No recipe search over L1 can pass H8 on these shards.

**Other shards.** The other committed shard sets under `benchmarks/results/` hold the same 9,585 dev claims scored by earlier pipeline versions, or a test split that may not be read. A gain on an older score is not a gain of the shipped checker, and picking the shard set that happens to show headroom would select on the outcome. No other shard set is tested.

**Synthetic surfaces: Lumen's search loses on regret (measured, run 50831079518).** It loses on both the noisy and the interaction surface (0/0/12 against Random, TPE and GP at every checkpoint), and its regret at 5 evaluations equals the start (1.460 and 7.140). Causes, read from `python/lumen_lab/recipe/search.py`: the guard crowns the default first and ranks the whole first population (8 points) before it can move; a candidate replaces the elite only if it is strictly better on training fitness and its Thresholdout answer (threshold 0.02, noise 0.01, budget 20 queries) is below zero; mutation is local; and there are only 4 generations. The guard exists to keep a noisy holdout from being overfitted, which these surfaces do not reward. Lumen has the fewest constraint violations (0.77 and 1.00), but only because it barely leaves a feasible start. That is not a claim.

**Decision on a redesigned search (estimate).** A Bayesian-optimisation or TPE proposer inside the guard would at best match the GP and TPE arms on smooth five-knob surfaces at 40 evaluations. The win rule needs the whole interval of the paired difference above zero, and a realistic chance of that is not seen. No retest of regret is preregistered, and the loss is recorded. A search redesign has value only where the learner has headroom, so the gate below comes first.

## The gate: G-R1, headroom of the adapter score

The only learner that could move verdicts past the margin is the adapter (L3). Its scores on full inputs come from the Stage 7b run, which saves every item's score and verdict for each arm (no text). G-R1 reads those files and costs no model read.

**Question.** If any acceptance cut on the `l1+l3` score could be picked with perfect knowledge of the labelled slices, would it beat the recorded verdicts on eval by more than the margin on enough subsets for a recipe search to matter?

**Method.** `lumen_lab.recipe.headroom.collection`, unchanged, for each subset and each Stage 7b seed (0 to 4). The claim scores are replaced by the `l1+l3` item scores of that seed, and the split is that seed's stream, sim-holdout and eval. The cut is chosen on all stream and sim-holdout claims with their true labels; eval BAcc is read at that cut. The rival is the recorded verdicts (`none`) on the same eval claims.

**Unit of analysis.** The subset: 11 units, each the mean over the 5 seeds of eval BAcc at the chosen cut minus the recorded verdicts' eval BAcc.

**Bar.** Pass if the gain is above 1.0 point (`recipe.fitness.MARGIN`) in at least 3 of 11 subsets. This is the H8-L3 pass condition (`2026-12-17-recipe-h8-l3.md`) and the headroom criterion of run 49906284941, unchanged.

**What it decides.**

- **Fail:** no recipe over L1 or L3 can pass H8 on these shards, because the gate uses more labels than any recipe has. The recipe-search loss is recorded as final for this data. No H8-L3 run and no search redesign is started.
- **Pass:** recipe search on L3 has headroom. This is necessary, not sufficient. It is not a win and is never reported as one. It makes the reduced H8-L3 design that `s7b-root-causes` owns (its owner decision O4) worth its compute.

**Power.** It cannot be simulated before the Stage 7b run, because no per-item adapter scores on full inputs exist. The recorded one-window run saved none per item. The Stage 7b preregistration puts H2's power for a true 1.0-point gain near 0.10 (estimate). The gate is an upper bound on any recipe's gain, so a fail is strong evidence, and a pass only opens the next test. Low power costs a missed chance, never a false claim.

**Data and seeds.** The committed dev shards of `benchmarks/results/aggrefact-2026-12-13-combiner-run1-shards`, through the Stage 7b item files. Split seeds 0 to 4, as Stage 7b records. No new seed is drawn and no test or lock split is read.

**Stopping rule.** G-R1 is computed once, after the Stage 7b scored run is committed and recomputed from its item files. If the Stage 7b run is voided or rerun, G-R1 waits for its committed rerun. If Stage 7b never runs, G-R1 stays not run and the recipe loss stands as recorded above. No bar, cut rule or margin changes after a number is seen.

## Owner decisions

- Reopening the loosening path (design 5.8) is the only change that could give L1 headroom; it would change a published rule.
- A compute plan for the reduced H8-L3 if G-R1 passes (owned by `s7b-root-causes`, O4).
