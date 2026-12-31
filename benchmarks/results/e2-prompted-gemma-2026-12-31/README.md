# Prompted Gemma-4-E4B (E2)

**Result: fail.** The rule in [the preregistration](../../../docs/prereg/2026-12-31-prompted-gemma.md) needs a dev-B balanced accuracy of 74.0. The chosen prompt reaches 72.63, with a 95% interval of 70.6 to 74.4.

| Prompt | AUROC on dev-A | AUROC on dev-B | Balanced accuracy on dev-B | Time per claim, median / p95 |
| --- | --- | --- | --- | --- |
| `parts` (chosen on dev-A) | 0.8424 | 0.8201 | 72.63 | 786 / 5,783 ms |
| `plain` | 0.8348 | 0.8089 | 72.40 | 605 / 4,236 ms |

Dev-B has 3,835 claims and the threshold is fitted on dev-A. The interval resamples claims inside each subset and label, 1,000 times, with the threshold held fixed. Its AUROC interval is 0.802 to 0.837. Times cover all 9,585 claims on two T4 GPUs with four requests at once on each, so they are not the time of a single request. Every claim got an answer, and 9 long documents were cut. [scores.json](scores.json) holds all numbers.

Share judged right with the `parts` prompt, in percent:

| Subset | Supported | Unsupported |
| --- | --- | --- |
| AggreFact-CNN | 92.8 | 27.8 |
| AggreFact-XSum | 54.5 | 87.0 |
| ClaimVerify | 86.6 | 63.4 |
| ExpertQA | 51.6 | 57.3 |
| FactCheck-GPT | 52.5 | 89.7 |
| Lfqa | 87.0 | 77.6 |
| RAGTruth | 85.4 | 72.1 |
| Reveal | 78.5 | 90.2 |
| TofuEval-MediaS | 90.4 | 46.1 |
| TofuEval-MeetB | 94.2 | 65.7 |
| Wice | 60.0 | 87.4 |

**What it suggests.** This is the highest dev-B AUROC of the checkers measured on this draw: `minicheck-roberta-large` with whole chunks has 0.799 and our base student 0.753. One threshold for all subsets does not turn that into the needed balanced accuracy. On AggreFact-CNN the model accepts 72% of the unsupported claims.

As the rule says, the model is not offered as it is, and tuning it needs its own rule. The product does not change.
