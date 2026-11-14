# 0011. The quality gate compares against a committed baseline

Status: accepted (M2)

## Context

The plan asks every pull request to fail when recall is significantly worse than `main` or drops by more than 3 points, on a deterministic smoke set, in under 3 minutes on CPU. Running the smoke set twice per pull request (once for the branch, once for `main`) doubles the build and the indexing time and still leaves `main` drifting under the comparison.

## Decision

- The smoke set is the template test set over the pinned Rust Book, generated with a fixed seed from documents sorted by URI, so every run produces the same questions without any LLM call. `--size 150` reserves a tenth for unanswerable questions, which need a foreign corpus, so the smoke set has 135 answerable questions.
- `benchmarks/gate/baseline.json` stores recall@2k per question text for the default pipeline. It is regenerated with `lumen-lab gate --update` in the same pull request that intentionally changes retrieval.
- `lumen-lab gate` pairs questions by text and runs a paired bootstrap (10,000 resamples). It fails when P(not worse) < 0.05, when the mean drop exceeds 3 points, or when more than 10% of the baseline questions are missing (the test set itself changed).
- The report goes to the job summary.

## Consequences

- A pull request that changes retrieval on purpose shows the new baseline in its diff, which makes the change reviewable.
- Template questions favour keyword retrieval, so the gate guards against regressions in plumbing and ranking, not against a weaker embedder on real questions. Stage-2 runs on synthetic and real questions cover that.
- ONNX numerics differ slightly between platforms; the paired bootstrap tolerates a handful of flips in both directions, and a consistent loss of four answers out of 135 still fails.
