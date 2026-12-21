# Redaction benchmark, validation

Measured on validation only. No test data exists yet. The preregistration is [`docs/prereg/2026-12-20-redaction.md`](../../../../docs/prereg/2026-12-20-redaction.md).

| File | Source |
| --- | --- |
| `scores.json`, `scores.md` | artifact `pii-validation-scores` of run 50832227319 at `ff80d68`, unchanged. `scores.json` holds the operating setting of every system that the test run uses. |
| `tab-check.json` | the same artifact, without the line `evaluation.py` prints before the JSON |
| `power-sensitivity.json` | `python -m lumen_lab.pii.run score` on the predictions of `lumen-main`, `gliner2-fastino`, `nvidia-gliner-pii`, `openmed-pii-small` and `gliner-pii-edge` from the same run |

`power-sensitivity.json` repeats the `power` block of `scores.json` exactly (standard error 0.02045, power 0.3259 at 0.03), which checks the local replay against the run. It adds the power at G test sizes of 1,260, 5,040 and 20,000 documents, the standard error of each half alone, and the power when the strongest rival is paired with the second, third and fourth.
