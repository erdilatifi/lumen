# B3 clean grounding data

Generated on Kaggle (`lumen-btm-b3-generate`, one T4, 32,453 s): Qwen3-8B Q8_0 writes, Qwen3-8B and Gemma-4-12B-it judge, and an item is kept only when both agree on its label. Documents are those B0 cleared, after the 8-word and WiCE-title overlap filter. No generated text is committed.

19,394 items (8,313 supported, 11,081 not supported). The plan's target is 20,000 to 40,000: 2,319 of 14,017 jobs were skipped at the time budget, so the set is 3% short. No keep rule depends on the count. On 2026-12-14 the owner chose to label the set as it is, with no top-up run.

| family | label | tried | kept | dropped for floor overlap |
| --- | --- | ---: | ---: | ---: |
| positive | supported | 9,151 | 6,708 | 0 |
| cross-chunk positive | supported | 2,524 | 1,605 | 0 |
| cross-chunk missing | not supported | 1,605 | 1,208 | 0 |
| sentence removal | not supported | 3,897 | 3,799 | 0 |
| negation | not supported | 4,634 | 4,163 | 0 |
| swap: word | not supported | | 530 | 0 |
| swap: entity | not supported | | 448 | 0 |
| swap: date | not supported | | 205 | 0 |
| swap: number | not supported | | 172 | 0 |
| swap: unit | not supported | | 33 | 0 |
| addition | not supported | 1,365 | 432 | 0 |
| scope | not supported | 463 | 91 | 0 |

The five swap rows share 1,953 tries and keep 1,388 items. Swaps and negations together are 29% of the set.

## Floor overlap

Before the retrain, every item was compared with the 106 swap items and the 100 human-label items: same normalised claim, a shared 8-word run of claim or passage, or claim word overlap of 0.8 or more. Nothing matched, so 0 items were dropped. The highest claim word overlap with any of the 206 floor claims is 0.24.

## Label check (P-B3)

### First check: failed

The owner labelled 200 items at seed 2 (65 positives, 15 cross-chunk positives, 20 each of the six negative families). 6 were wrong, a one-sided 95% upper bound of 5.83%, so it fails at any tolerance on the family limit as well as at 2% on the rate.

| family | wrong | of | judges' "supported" probability on the wrong items |
| --- | ---: | ---: | --- |
| scope | 3 | 20 | 0.00/0.00, 0.09/0.00, 0.06/0.10 |
| addition | 2 | 20 | 0.43/0.00, 0.27/0.14 |
| swap | 1 | 20 | 0.44/0.00 |
| all other families | 0 | 140 | |

All six were meant to be unsupported and the owner read them as supported: a scope edit that did not strengthen the claim, a date range widened into a weaker claim, and added details that follow from the passage.

### Redesign

As in the pre-registration addendum: an unsupported item needs both judges below 0.05, and the scope family is dropped. 18,796 of 19,394 items remain. The rules were chosen after seeing the six items.

The second sample is 200 items at seed 3, none of them labelled before: 61 positives, 19 cross-chunk positives, and 24 each of sentence removal, cross-chunk missing, swap, addition and negation.

### Second check: passed at B2's 6% tolerance

The owner labelled all 200. 4 were wrong, a one-sided 95% upper bound of 4.52%.

| family | wrong | of |
| --- | ---: | ---: |
| cross-chunk missing | 2 | 24 |
| cross-chunk positive | 1 | 19 |
| positive | 1 | 61 |
| addition, swap, negation, sentence removal | 0 | 96 |

No family has more than 2 wrong. B2 measured a noise tolerance of 6% ([btm-b2-runs.md](btm-b2-runs.md)), and 4.52% is at or below it, so **P-B3 passes** on the redesigned data of 18,796 items. It would have failed at a 3% tolerance or at the 2% fallback. The B2 runs that set the tolerance cannot resolve a 0.5-point loss, so this pass is weaker than the 6% figure suggests.

### How weak the pass is

P-B3 passed only because B2 measured a 6% tolerance: 4.52% is over 3% and over the 2% fallback. That 6% rests on two seeds per flip rate, and both loss intervals reach past the 0.5-point line.

Planned after the quota reset on 2026-12-19, not yet run: seeds 2 and 3 of arm G at base size with 0%, 3% and 6% of labels flipped (`train_b2.py`, group `tolerance`, about 4 Kaggle hours), to read the losses from four seeds. Under the pre-registration addendum of 2026-12-15 the four-seed result binds if it is lower: a tolerance below 4.52% fails P-B3.

