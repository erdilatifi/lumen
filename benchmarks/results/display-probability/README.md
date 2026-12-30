# Displayed probability, scored run

The one scored run of [2026-12-22-display-probability.md](../../../docs/prereg/2026-12-22-display-probability.md) with [addendum 1](../../../docs/prereg/2026-12-22-display-probability-addendum-1.md).

- GitHub Actions run 51200228449, `display-eval.yml` with `unseen=true`, frozen commit `b45d97ae90ce4a981fe7bae97fa53a99b788c9eb`. A run before it, 51197692954, computed only A1 and A2 on the data already seen.
- Checker: `nli-deberta-v3-xsmall`, supported cut 0.86. 8,649 claims scored, none retried, none failed.
- Files, unchanged from the run's artifacts: `seen.json` (SHA-256 `b8e962124f3a63f5467ef4c6e5bb1f3b31dbad07e12fbaa73f81fb69b3729933`), `unseen.json` (SHA-256 `7fe36cb852451d5bb817e007ff0b820a68c0f0fc9e0c3fd813be6db024bdf488`) and `scores/`, which holds scores, labels and hashes but no dataset text.

## Verdicts

Gain is the Brier score of the raw score minus that of the displayed probability, at 50 labels. Above 0 is better than the raw score.

| Bar | Result | Outcome |
| --- | --- | --- |
| A1, mean gain on 11 seen subsets, lower end above 0 | 0.127, 95% interval 0.060 to 0.202 | **passes** |
| A2, no seen subset worse by more than 0.02 | smallest gain 0.009 (Wice) | **passes** |
| B1, mean gain on the unseen sets, lower end above 0 | 0.069, 95% interval 0.052 to 0.076 | **passes** |
| B2, no unseen set worse by more than 0.02 | smallest gain 0.015 (FaithDial) | **passes** |

| Unseen set | Claims used | Supported | Groups | Gain at 50 labels |
| --- | --- | --- | --- | --- |
| HAGRID | 2,532 | 1,986 | 890 | 0.116 |
| FaithDial | 2,946 | 575 | 719 | 0.015 |
| VitaminC | 2,848 | 1,390 | 122 | 0.075 |

Claims used are those left after the 323 claims whose verdict a rule set were removed.

## Against other methods

At 50 labels on the unseen sets the mean Brier score is 0.237 for the raw score, 0.168 for Platt (the feature), 0.164 for beta calibration, 0.171 for isotonic regression, 0.161 for Venn-Abers and 0.196 for the constant base rate.

No difference is shown between Platt and any rival, because the rule asks for the whole interval on one side in both A and B. On the unseen sets alone Venn-Abers is better than Platt by 0.006 (interval 0.002 to 0.012), and on the seen sets alone Platt is better than isotonic by 0.007 (interval 0.004 to 0.009).

## What this does not show

- The probability is closer to the truth than the raw score. It is not exact: with 50 labels its calibration error on the unseen sets is still 0.110, against 0.224 for the raw score.
- The product shows a number only after its own rule passes. In the simulation that was so in 21% of the draws at 50 labels, 41% at 100 and 64% at 200. In the draws where it was shown at 50 labels, the lowest gain was -0.009.
- B1 speaks about these three sets and not about all collections. The sets are English, and HAGRID covers only sentences with exactly one citation.

The preregistration allows the feature to be on by default after this result. It is still off: turning it on is a separate decision.
