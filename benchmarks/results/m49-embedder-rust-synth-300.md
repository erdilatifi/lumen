# m49-embedder-rust-synth-300

Data source: **synthetic**. Intervals are bootstrap 95%.

| Config | Recall@2k | Context precision | MRR | nDCG@10 | p95 ms |
| --- | --- | --- | --- | --- | --- |
| commercial/hybrid | 0.878 [0.768, 0.963] | 0.817 [0.699, 0.920] | 0.781 [0.655, 0.900] | 0.735 [0.620, 0.845] | 72 |
| default-context/hybrid | 0.865 [0.754, 0.956] | 0.805 [0.677, 0.918] | 0.784 [0.648, 0.901] | 0.726 [0.609, 0.838] | 90 |
| commercial/dense | 0.833 [0.702, 0.944] | 0.721 [0.593, 0.841] | 0.704 [0.560, 0.834] | 0.664 [0.537, 0.784] | 7 |
| default-context/dense | 0.808 [0.672, 0.930] | 0.840 [0.720, 0.940] | 0.766 [0.630, 0.893] | 0.687 [0.555, 0.812] | 6 |

Paired against `default-context/hybrid` on 25 shared questions (recall_at_budget); sign-flip permutation p, Benjamini-Hochberg at q=0.10.

| Config | Delta [95%] | p | MDE | Verdict |
| --- | --- | --- | --- | --- |
| commercial/dense | -0.032 [-0.124, +0.051] | 0.507 | 0.135 | not distinguishable |
| commercial/hybrid | +0.013 [+0.000, +0.039] | 0.499 | 0.036 | not distinguishable |
| default-context/dense | -0.057 [-0.144, +0.000] | 0.507 | 0.111 | not distinguishable |
