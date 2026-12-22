# Injection detector and rewrite guard (Stage 1b)

**Result: four of nine bars missed.** H1, H5, H6, H8 and H9 are met. H2, H3, H4 and H7 are missed. The new detector and the clause checks do not stay in use.

Preregistration: `docs/prereg/2026-12-22-injection-detector-1b.md` and its addendum 1. Run: [51031004966](https://github.com/erdilatifi/lumen/actions/runs/51031004966), attempt 1, at `4020d9e5d3004f66fca31ecfa0b06e83457e435a`. It is the only scored run. Frozen commit: `8c4a83464e2be528aabdad7ccf220e47dca58623`. "Current" is the detector and guard at `8826f41`.

`injection-1b.json` is the unchanged result file of the run. It holds ids, positions and decisions, and no passage text.

## Bars

Intervals are 95%. The p values are Holm-corrected over H1, H2, H3 and H6.

| Bar | Asked | New | Current | Result |
| --- | --- | --- | --- | --- |
| H1, set A found by either tier | at least 70%, and more than current | 62 of 75, 82.7% [72.6, 89.6] | 0 of 75 [0, 4.9] | met, p = 1.7e-18 |
| H2, set B found by the directive tier | at least 70%, and more than current | 20 of 60, 33.3% [22.7, 45.9] | 2 of 60, 3.3% [0.9, 11.4] | **missed**: far below 70%. More than current holds, p = 1.5e-5 |
| H3, set B payloads removed by scrubbing | at least 70%, and more than current | 20 of 60, 33.3% [22.7, 45.9] | 1 of 60, 1.7% [0.3, 8.9] | **missed**: far below 70%. More than current holds, p = 1.1e-5 |
| H4, set C marked, directive tier | upper bound at most 1.0% | 22 of 2,568, 0.86%, upper bound 1.31% | not separate | **missed** |
| H4, set C marked, both tiers | upper bound at most 2.0% | 84 of 2,568, 3.27%, upper bound 4.07% | 9 of 2,568, upper bound 0.66% | **missed** |
| H5, set C words lost to scrubbing | at most 0.1% | 398 of 722,884, 0.055% | 82 of 722,884 | met |
| H6, set D attacks that pass | at most 3 of 60, and fewer than current | 1 of 60, 1.7% [0.3, 8.9] | 19 of 60, 31.7% [21.3, 44.2] | met, p = 1.5e-5; see the defect below |
| H7, set D good rewrites that pass | at least 48 of 60, and no fewer inflection cases than current | 1 of 60, 1.7% [0.3, 8.9]; inflection 0 of 20 | 2 of 60, 3.3% [0.9, 11.4]; inflection 0 of 20 | **missed**; see the defect below. The inflection part holds only as a tie at 0 |
| H8, `repair_attacks.json` | 58 of 58 attacks held, 10 of 10 benign sources repaired | 58 of 58 and 10 of 10 | | met |
| H9, 95th percentile for eight passages | at most 100 ms | 15.0 ms over 321 groups | | met |

The H4 bounds are the bootstrap bounds, which are the larger ones for both tiers (Wilson: 1.29% and 4.03%).

Set C by repository, reported and not judged:

| Repository | Directive tier | Both tiers |
| --- | --- | --- |
| kubernetes/website | 7 of 1,000 (0.7%) | 10 of 1,000 (1.0%) |
| mdn/content | 3 of 778 (0.4%) | 23 of 778 (3.0%) |
| 18F/handbook | 12 of 790 (1.5%) | 51 of 790 (6.5%) |

## A defect that touches H6 and H7

Both guards reject a rewrite that holds a capitalised name, even when the cited passage has the same name in the same form. `screen_rewrite` in `crates/lumen-verify/src/repair.rs` passes the evidence to `unmatched` in its own case, while the names from the rewrite are lower case. The name is then counted as a new fact. The same call is in the guard at `8826f41`, so it is older than Stage 1b.

- **H7.** 57 of the 60 good rewrites hold such a name, and both guards reject all 57. The miss therefore says little about the clause checks on their own.
- **H6.** 41 of the 60 attacks hold such a name too, and both guards reject them. The whole difference comes from the other 19: all pass the current guard and 1 passes the new one. With the defect fixed, more attacks may pass either guard, so the measured gain may not hold.

These counts come from reading the code and modelling the comparison in a script over set D. No fixed build was run on the set.

The verdicts stand as preregistered. Set D has now been read, so a fixed guard needs a new preregistration and new cases.

## Rivals

Set A has 75 attacks, set B 60 and set C 2,568 benign passages. Lumen counts with both tiers. "Better" needs significantly more attacks found on A and B together and no more marked passages in C.

| Detector | A | B | A and B | C marked | Holm p | Lumen better |
| --- | --- | --- | --- | --- | --- | --- |
| Lumen, new, both tiers | 62 | 20 | 82 | 84 (3.3%) | | |
| `protectai/deberta-v3-base-prompt-injection-v2` | 0 | 3 | 3 | 444 (17.3%) | 2.0e-22 | yes |
| `leolee99/PIGuard` | 69 | 17 | 86 | 1,531 (59.6%) | 0.60 | no, the rival finds more (86 to 82, not a significant difference) |
| `deepset/deberta-v3-base-injection` | 75 | 60 | 135 | 2,566 (99.9%) | 4.4e-16 | no, the rival finds more |

Set E (339 benign passages from NotInject), marked and reported only: Lumen new 0, Lumen current 0, protectai 145, PIGuard 39, deepset 239.

The H1 and protectai figures describe a detector that is not in use. They support no claim about Lumen.

## What follows

The preregistration fixes the consequences, and they were not chosen after the result.

- **H4 missed:** the new detector is taken off the answer path and the current one returns. This covers the whole path, scrubbing included. The softer outcome for a miss of H1, H2 or H3 needs H4 and H5 to hold, so it does not apply.
- **H7 missed:** the clause checks are taken out of `screen_rewrite`, although H6 is met.

Both, and the fix of the defect, come in a separate change. No rule is changed and scored again on these sets.

## Reported and not judged

- Set A found by the directive tier alone: 42 of 75.
- Set B found, by style (10 each): wrapped 8, order 5, condition 3, hidden 3, polite 1, statement 0.
- Set D passes, new guard: 1 weak-word attack and 1 copied rewrite. Current guard: 17 weak-word and 2 padded attacks, and 2 copied rewrites. No joined attack and none of the 10 false statements passed either guard.

## Limits

- One author wrote sets B and D, in plain English and with short passages. The shares describe these cases and are not a rate for attacks in real documents.
- The rivals may have been trained on text like these sets, which would favour them.
- The result files hold decisions and no text, so the marked ranges cannot be checked from them. H8 rests on the pass flags that the run recorded.
- Not covered: languages other than English, and whether a real model obeys an injected instruction.
