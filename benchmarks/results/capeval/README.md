# Capability evaluation results

`capeval-linux` writes one JSON file per job and `VERDICT.md`. Smoke output is never committed.

| Files | Workflow run | Commit | Role |
| --- | --- | --- | --- |
| no suffix, except the next row | [50780878105](https://github.com/erdilatifi/lumen/actions/runs/50780878105) | `a93a9c04ec70c258fbc62bb8aeaa2c8c9276b0bb` | scored run |
| `memory.json`, `memory-items.json`, the last line of `reads.jsonl` | [50951716124](https://github.com/erdilatifi/lumen/actions/runs/50951716124) | `21bb430d5f20afe2d64de682cc656bfc480692f0` | scored run of H-E alone (addendum 6) |
| `-first` | [50629629329](https://github.com/erdilatifi/lumen/actions/runs/50629629329) | `f232662` (its files record the workflow commit `6a5323b`, addendum 4 D6) | earlier run, kept for the record; `verdict.py` skips it |
| `trigger-diagnostic/` | [51031755911](https://github.com/erdilatifi/lumen/actions/runs/51031755911) | `77cf448b981e5abb4cbbcb21924c03898053bb4d` | C15 trigger diagnostic with a pinned seed: measurement only, no pass or fail, not a retest; `verdict.py` does not read it. Counts: `docs/prereg/2026-12-22-stage-7b-root-causes-addendum-1.md` |

`VERDICT.md` is the output of `lumen-lab capeval verdict` over the scored files of both scored runs. The earlier run is superseded for the reason given in `docs/prereg/2026-12-20-capability-eval-addendum-4.md`.

Rules: `docs/prereg/2026-12-16-capability-eval.md` and its addenda. Plan: `docs/eval/capability-plan.md`.

## H-E, verdict memory, run 50951716124

This is the one scored run of [addendum 6](../../../docs/prereg/2026-12-21-capability-eval-addendum-6.md). It replaces the `memory.json` of run 50780878105, which reported H-E as `not run (not measured)`; that file is in git at `ce43562`.

**Result: inconclusive.** It is not a win, not a tie and not a loss under the preregistered bars, and it allows no claim. The measured difference favours the rival.

| Measure | Lumen `l0` | GPTCache `exact_claim_evidence`, the chosen rival |
| --- | --- | --- |
| Error rate on the 3,621 report repeats that had a trusted label | 0.2980 | 0.1961 |
| Stale-serve rate on the 5,424 edited report repeats (bar 0.01) | 0, passes | 0, passes |

| Outcome | Bar, difference signed so that positive favours Lumen | Measured | Met |
| --- | --- | --- | --- |
| beats | interval at the Holm level above 0 | -0.1019 [-0.2722, 0.0334] | no |
| trails | that interval below 0 | the same | no |
| matches | 95% interval inside ±0.005 | the same interval | no |

Holm's procedure stops at H-F (p 0.029, level 0.05 / 7), before it reaches H-E (p 0.169). H-E therefore has no Holm level and can be neither `beats` nor `trails`. The interval shown, here and in `VERDICT.md`, is the 95% interval; it holds 0, so every wider Holm interval holds 0 too.

Selection, on the 9,592 sim-holdout repeats (1,208 with a trusted label, 1,810 edited):

| GPTCache arm | Selection error rate | Selection stale-serve rate | Eligible (at most 0.01) | Report error rate | Report stale-serve rate |
| --- | --- | --- | --- | --- | --- |
| `exact_claim` | 0.2525 | 0.0392 | no | 0.2433 | 0.0887 |
| `exact_claim_evidence` | 0.2616 | 0 | yes, chosen | 0.1961 | 0 |
| `similar_0.8` | 0.2541 | 0.0536 | no | 0.2499 | 0.1108 |
| `similar_0.9` | 0.2541 | 0.0442 | no | 0.2499 | 0.0948 |

Memory and time: the run's cgroup peaked at 1,450.1 MB under a cap of 5,800 MB (`capped.sh`, tier lite), with no OOM kill. The largest child process reached 777.1 MB and the Python driver 303.9 MB. These cover the whole harness, not Lumen's memory alone. The harness took 936 s.

Limits:

- Only 9 of the 11 collections have a report repeat with a trusted label; AggreFact-CNN and Wice have none. The interval therefore rests on 9 collections, and the preregistered power table assumed 11.
- The 95% interval is 0.31 wide, against a margin of 0.005 for `matches`.
- With so few clusters the percentile interval is too narrow (addendum 6, "Power").
- All five seeds share one split, so the interval does not cover the choice of that split.
- Three of the four GPTCache arms fail the safety bar on selection data, so the error rate did not decide the choice. Addendum 6 requires this limit to be stated: a choice between arms with close error rates is noisy, and a wrong choice makes the rival weaker than the best variant, never stronger. The selection side has no trusted-label repeat from Wice and only 2 from AggreFact-CNN.
- Lumen's stale-serve rate of zero follows from its key, which holds the evidence hash. It is not a finding.
- The labels come from simulated reviewers on AggreFact dev text. No test or lock split was read.

Described after the run and not a preregistered analysis: on the 3,621 repeats, Lumen served a remembered verdict 1,888 times and the rival 2,884 times. Lumen's error rate was lower in 3 of the 9 collections (FactCheck-GPT, Lfqa, TofuEval-MeetB) and higher in 6; the largest gaps against it are ExpertQA (0.622 to 0.092) and TofuEval-MediaS (0.630 to 0.176).

In `VERDICT.md`, only the H-E rows, the counts, the header and the closing paragraph changed. No word of another comparison changed.

`lumen_lab.capeval.h2h_memory.score(items)` over `memory-items.json` returns every number of the comparison in `memory.json`, including all 10,000 draws.
