# Cascade on the calibration split

2617 checkable sentences (338 unsupported) in 360 clusters. Labels: calibration split, primary answers, external human labels (RAGTruth QA). Band [0.3, 0.9), chosen on the fit split.

| Backend | AUROC [95% CI] | p50 ms | p95 ms | Peak working set | Load ms |
| --- | --- | --- | --- | --- | --- |
| nli-deberta-v3-xsmall | 0.755 [0.722, 0.787] | 7465.5 | 16582.3 | 0.38 GB | n/a |
| nli-deberta-v3-small | 0.748 [0.710, 0.783] | 4290.6 | 17618.0 | 0.54 GB | n/a |
| cascade | 0.758 [0.724, 0.791] | 7186.2 | 20091.4 | 1.01 GB | 1095 |

Cascade minus large AUROC: 0.010 [-0.006, 0.027]. Escalated 482 sentences (0.184).

T5 latency: cascade p50 is 0.96x the xsmall p50, limit 3x: met.
T5 accuracy: cascade AUROC against floor 0.728: met.
T5: met.

## LTT, cascade path (bound for Phase 8)

| Preset | m_u | Target | Chosen | Released at chosen |
| --- | --- | --- | --- | --- |
| high | 0.0 | 0.0100 | none | n/a |
| high | 0.05 | 0.0095 | none | n/a |
| high | 0.1 | 0.0090 | none | n/a |
| certified | 0.0 | 0.0500 | none | n/a |
| certified | 0.05 | 0.0475 | none | n/a |
| certified | 0.1 | 0.0450 | none | n/a |

## LTT, xsmall only (descriptive)

| Preset | m_u | Target | Chosen | Released at chosen |
| --- | --- | --- | --- | --- |
| high | 0.0 | 0.0100 | none | n/a |
| high | 0.05 | 0.0095 | none | n/a |
| high | 0.1 | 0.0090 | none | n/a |
| certified | 0.0 | 0.0500 | none | n/a |
| certified | 0.05 | 0.0475 | none | n/a |
| certified | 0.1 | 0.0450 | none | n/a |
