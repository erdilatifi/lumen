# m16-reader-fit

Dev tier only. Reader margin from tinyroberta-squad2 (cc-by-4.0). Fit on gated half 0, scored on gated half 1.

| Run | Fit | Held | w_reader | Log loss without | Log loss with | Δ log loss [95% CI] | p | Brier without | Brier with | Δ Brier [95% CI] | p |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| m16-r | 48 | 46 | 0.101 | 0.6578 | 0.6439 | -0.0138 [-0.1013, +0.0800] | 0.768 | 0.2352 | 0.2263 | -0.0089 [-0.0450, +0.0283] | 0.642 |
| m16-rr | 64 | 67 | 0.008 | 0.7019 | 0.6992 | -0.0027 [-0.0098, +0.0043] | 0.452 | 0.2542 | 0.2529 | -0.0013 [-0.0047, +0.0020] | 0.448 |

BH at q 0.10 over 4 tests: 0 distinguishable.
