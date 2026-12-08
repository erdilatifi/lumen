# Grounding stage 4: typed guards to the ship rule

Fixed on 2026-12-08, before any change to `typed.rs` and before any new measurement. Source: stage 4 of the grounding plan.

## Question

Can the `unit`, `date`, `version` and `identifier` guards reach the ship rule: two-sided 95% Clopper-Pearson lower bounds of at least 80% for both the fire rate and the hold rate on the test half of `benchmarks/labels/guards/`?

## Fitting

- Changes to `crates/lumen-verify/src/typed.rs` are fitted only on items with `split: dev` in `benchmarks/labels/guards/*.jsonl` and on new items written for this stage in `benchmarks/labels/guards/dev-s4.jsonl` under `definition.md`.
- No test item, no reworded item and no entry of the miss list in `guards-check.json` is read.
- `entity` is out of scope. `number` already ships and must stay at its current result.

## Measurement

- The test half is read once, with the guard code committed, by `lumen lab guards`.
- This is the second read of this half. The first was at `c45a6e0`. The result is reported with that fact next to it and goes to `benchmarks/results/guards-check-s4.{json,md}`; the first record is not changed.

## Decision

- A kind ships (is added to `SHIPPED`) only if both lower bounds are at least 80%.
- A kind whose hold-rate lower bound is below 80% stops.
- `number` stays shipped only if both of its lower bounds are still at least 80%; otherwise the change that broke it is reverted before anything is shipped.
- No second read after a miss.
- AggreFact dev BAcc and AUROC are measured with the shipped set, against the stage 3 head, for the record. A loss of more than 0.5 BAcc blocks the port of that kind.
