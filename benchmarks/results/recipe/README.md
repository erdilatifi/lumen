# Recipe evolution and H8 (S10)

Preregistration: `docs/prereg/2026-12-16-recipe-h8.md`. Run: `lumen-lab recipe h8` on Linux CI (`recipe-linux.yml`, run 49893148347), 598 s, seeds 0 to 2 for the search and 0 to 4 for the held-out cells. Files: `linux-h8.json` (every fold, winner and cell) and `linux-recipe.json` (the shipped artefact).

## H8: fail

The second generation saved 0 labels against the first: mean 0.0, 95% interval [0.0, 0.0] over 11 subsets and 55 cells.

The comparison cannot separate recipes on this data:

- In all 55 cells the recorded verdicts already meet the target (within 1.0 point of the oracle plateau), so L\* is 0 for both generations. No cell is censored.
- The area under the curve is identical in all 55 cells (difference 0.0).
- In the committed dev shards no claim the checker called supported scores below 0.55, so a cut between 0.5 and 0.55 changes no verdict. The `l1` arm can only tighten (the loosening path is closed, design 5.8).

So the fold winners and the domain elites are choices among ties. They carry no evidence that they learn faster than the shipped recipe.

The preregistration allows no rerun for a degenerate metric, and none was made.

## The artefact

`linux-recipe.json` records `"h8": "fail"`. Staged in a deployment it shadows and is then refused at gate G4, so the shipped recipe stays. `the_shipped_artefact_is_refused_because_h8_failed` in `crates/lumen-store/src/artefacts/recipes/tests.rs` checks that with this file.

## Memory

Peak resident size per process: Python 66 MB, `lumen` 66 MB, against the 2.0 GB limit.
