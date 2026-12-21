# Capability evaluation results

`capeval-linux` writes one JSON file per job and `VERDICT.md`. Smoke output is never committed.

| Files | Workflow run | Commit | Role |
| --- | --- | --- | --- |
| no suffix | [50780878105](https://github.com/erdilatifi/lumen/actions/runs/50780878105) | `a93a9c04ec70c258fbc62bb8aeaa2c8c9276b0bb` | scored run |
| `-first` | [50629629329](https://github.com/erdilatifi/lumen/actions/runs/50629629329) | `f232662` (its files record the workflow commit `6a5323b`, addendum 4 D6) | earlier run, kept for the record; `verdict.py` skips it |

`VERDICT.md` is the output of `lumen-lab capeval verdict` over the scored files. The earlier run is superseded for the reason given in `docs/prereg/2026-12-20-capability-eval-addendum-4.md`.

Rules: `docs/prereg/2026-12-16-capability-eval.md` and its addenda. Plan: `docs/eval/capability-plan.md`.
