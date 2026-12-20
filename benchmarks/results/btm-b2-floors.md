# B2 floor checks

Swaps: at least 101 of 106 caught. Human labels: at least 94 of 100 with kappa at least 0.60.

| checkpoint | arm G mix | supported cut | swaps | human labels | kappa |
| --- | --- | ---: | ---: | ---: | ---: |
| btm-g-small-s0 | no constructed negatives | 0.5 (placeholder) | 102 | 93 | 0.85 |
| btm-g-base-s0 | no constructed negatives | 0.5 (placeholder) | 101 | 93 | 0.85 |
| btm-g-small-s0 | no constructed negatives | 0.3973 (dev-A) | 100 | 92 | 0.83 |
| btm-g-base-s0 | no constructed negatives | 0.4928 (dev-A) | 101 | 93 | 0.85 |
| btm-g-small-s0 | with B3 swaps, negations, positives | 0.7263 (dev-A) | 102 | 94 | 0.87 |
| btm-g-base-s0 | with B3 swaps, negations, positives | 0.6637 (dev-A) | 101 | 95 | 0.89 |

The placeholder rows were provisional. The dev-A rows replace them: the cut is fitted on dev-A, as in the pre-registration addendum of 2026-12-14. At that cut small misses both floors and base misses the human-label floor, so neither passes.

## Dev-B scores at the same cut

Run 49223329241, 3,835 dev-B claims, one seed each.

| checkpoint | average balanced accuracy | AUROC |
| --- | ---: | ---: |
| btm-g-small-s0 | 67.21 | 0.7297 |
| btm-g-base-s0 | 69.45 | 0.7391 |

The human-label misses are claims with a negation or a swapped word that are called supported. Arm G had no constructed example of either, so the mix now adds B3 swaps, negations and their positives, each twice. Those items have not passed P-B3's label check, which B2 research checkpoints do not require and B4 does.

Floor-overlap drop count of the retrained mix: 0 of 19,394 B3 items (see [btm-b3-data.md](btm-b3-data.md)).

## Retrained checkpoints

Both pass both floors at their dev-A cuts, with no B3 item overlapping a floor item. The margins are thin: small is at the human-label floor and base at the swap floor.

Dev-B, run 49271871658, 3,835 claims, one seed each:

| checkpoint | average balanced accuracy | change | AUROC | change |
| --- | ---: | ---: | ---: | ---: |
| btm-g-small-s0 | 68.41 | +1.20 | 0.7405 | +0.0108 |
| btm-g-base-s0 | 68.60 | -0.85 | 0.7332 | -0.0059 |

The changes are against the mix without constructed negatives. One seed each cannot separate them from seed noise.
