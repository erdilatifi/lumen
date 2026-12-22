# Addendum 1 to the judge preregistration

Written on 2026-12-22, before the feature exists and before any judge or MiniCheck was called for it. It belongs to [`2026-12-22-remote-judge.md`](2026-12-22-remote-judge.md), which stays as it was: SHA-256 `b8ddbdf35ec458e13f0222f8e0a0815f6ccb7b7d9e64179794a180a5d9739fbb`. Where the two differ, this addendum holds. No pass bar is changed.

It does three things: it takes the RAGTruth subset out of Part K, it writes out the counting rules that the preregistration only cited, and it gives a verdict to outcomes that had none.

## 1. RAGTruth leaves Part K

[`2026-11-23-ragtruth-reference.md`](2026-11-23-ragtruth-reference.md) locked 360 RAGTruth question groups and reserved 360 more for calibration. LLM-AggreFact has a RAGTruth subset with 1,000 dev claims. Whether some of them come from those groups has not been checked, and an overlap cannot be ruled out. [`2026-12-22-repair.md`](2026-12-22-repair.md) leaves the subset out for the same reason.

- The 1,000 claims are not sent to any judge or to MiniCheck, in practice or in the scored run.
- dev-A and dev-B are first split as before, by `keep.py` over all 11 subsets. Then the RAGTruth claims are taken out. Every other claim keeps its side. dev-A has 5,150 claims and dev-B 3,435.
- Practice, the 48% limit, K1, K2, K4b, K5 and the repeat of 200 claims use the ten remaining subsets. "Averaged over the 11 subsets" reads "averaged over the ten subsets".
- Every published figure of Part K says "ten subsets, without RAGTruth". It is not compared with figures over 11 subsets.
- The RAGTruth floor of K4a stays. It reads the fit split only, which the reference preregistration leaves open for this kind of use.

**Power.** Recomputed for the ten subsets with `benchmarks/aggrefact/judge_power.py`; results in `benchmarks/results/judge-power-5b.json`. Same assumptions as the first table (estimate):

| Band | Judge right on claims sent | Gain | Half width of interval | Chance to pass K1 | Same, with 11 subsets |
| --- | --- | --- | --- | --- | --- |
| `[0.1, 0.95)` | 66% | 2.1 | 1.7 | 71% | 76% |
| | 68% | 2.6 | 1.7 | 94% | 96% |
| | 70% | 3.1 | 1.7 | 99% | over 99% |
| `[0.1, 0.99)` | 68% | 2.0 | 2.1 | 44% | 52% |
| | 70% | 2.9 | 2.1 | 87% | 87% |
| | 72% | 3.7 | 2.1 | 99% | 99% |
| `[0.05, 0.99)` | 68% | 2.6 | 2.3 | 64% | 79% |
| | 70% | 3.6 | 2.3 | 95% | 98% |
| | 72% | 4.5 | 2.3 | over 99% | over 99% |

The last column is this script on all 11 subsets. It gives the same 2,884 practice calls as the preregistration and gains within 0.2 points of its table, but a lower chance to pass, by up to 16 percentage points in the rows shown. The method behind the first table is not written down, so the lower values here are the ones to plan with. A true gain under about 3 points can be missed.

**Calls.** Practice needs 2,551 calls per candidate instead of 2,884, and every checkable sentence of dev-B is 3,767 calls. The other rows of the compute table stay as upper limits.

**Part H.** P-B11 sets its bar of 77.1 on dev-B with 11 subsets, and its test read includes RAGTruth claims too. This addendum does not change P-B11. Part H does not start until a further addendum, written before any hosted call, settles whether those claims may be sent and what the bar then is.

## 2. Counting rules

These replace the reference to "the design (sections 2 to 4)". The design is not public, and nothing outside this file and the preregistration is needed to count a result.

**What the judge sees.** One request per sentence: the fixed instructions, the sentence, the question where there is one, and the cited passages up to 12,000 characters. If the passages are longer, those with the highest local score go first and the rest is cut.

**What it answers.** A verdict (`supported`, `unsupported` or `uncertain`), a quote and a confidence from 0 to 1.

| Answer | Counts as |
| --- | --- |
| `supported`, with a valid quote and a confidence at or above the cut | supported, if no local rule then refuses it |
| `supported`, without a valid quote or below the cut | `uncertain` |
| `unsupported` | not supported; `uncertain` if passages were cut |
| `uncertain`, or any answer outside the format | `uncertain` |

**Valid quote.** At least 12 characters, not made of redaction markers only, and found in the text that was sent, after the same character clean-up on both sides and with runs of spaces joined.

**Local rules.** After `supported`, the rules named in the preregistration run again, on the original text and the passage that holds the quote. A refusal stands.

**Redacted text (Part H only).** Equal masked values get the same number and different values different numbers. A sentence with a masked value that is not among the masked values of the sent passages cannot count as supported. A sentence that the redaction rules cannot process is not sent and is `uncertain`.

**Privacy tests.** The last paragraph on outcomes speaks of "the privacy tests in the design". They are committed with the build, and the freeze addendum names their file. They cover collection policy, consent, the no-LLM switch, where a request may go, and deletion.

## 3. Outcomes that had no verdict

| Outcome | Verdict |
| --- | --- |
| Practice: over 2% of a Qwen model's calls are broken after two more tries | that model is dropped. If both are, there is no scored run and Part K ends as "not finished" |
| Practice: over 2% of MiniCheck's calls are broken | K2 is "not tested". The judge goes on |
| Runners stop or run out of free time, in practice or in the scored run | a pause, not a result. No accuracy figure is read, and the run resumes from the ledger. If the scored run is not complete 30 days after its first call, Part K ends as "not finished" |
| The one new run after a void run is void too | Part K ends as "not finished". There is no third run |
| The scoring code crashes or has a bug, and the answers are complete | the code is fixed in its own commit and run on the same answers. No call is repeated. If an accuracy figure had already been seen, both figures are published, with the reason |
| Over 2% of dev-B claims have no local score | K1 is "not tested", which has the same consequence as a failed K1. K2 is "not tested" too |
| Over 2% of set U claims have no local score | K3 is "not tested" |
| Fewer than 50 claims are left for K4b | K4b is "not tested", which has the same consequence as a failed K4b |
| No subset has enough claims for K5 | K5 is "not tested" |
| The repeat of 200 claims breaks | reported as missing. It decides nothing |
| K3's interval lies wholly below 0 | the judge stays experimental even if K1 and K4 pass, and the documentation names the loss |

"Not finished" means: the switch stays off, the judge stays experimental, nothing is claimed, and the cause is published.

## Reads for this addendum

The committed dev scores and labels of run 48291373993, for the power table and the counts. RAGTruth rows of that run were used only for the column with 11 subsets. No model was run, no dataset text was opened, and no lock, calibration or test split was read. The read is logged in `benchmarks/aggrefact/reads.jsonl`.
