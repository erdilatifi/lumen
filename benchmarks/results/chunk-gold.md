# Chunk-ID gold against span gold

- date: 2026-11-21
- sha: b21c53f30aa4a7bbc642aa7b7ec32bc07ece8c0d (working tree had changes)
- study: C:/Users/Admin/Desktop/lumen/benchmarks/chunk-gold.yaml
- tiers read: dev only; confirm and sealed not read
- retrieval: hybrid, k 20, budget 2000 tokens, no rerank
- seed: 7
- resamples: 10000
- Pre-registration: `docs/prereg/2026-11-20-chunk-gold.md`

## Primary comparison

Configurations ranked by mean `recall_at_budget` under span gold and under chunk gold (`overlap` matching, reference = the default index). τ is Kendall τ-b with a 95% bootstrap interval over questions. A significant flip is a pair that span gold separates (paired permutation test, Benjamini-Hochberg q = 0.05 over the 15 pairs) and chunk gold orders the other way.

| Corpus | Questions | τ | Flips of 15 | Significant flips | Pairs span gold separates | Verdict |
| --- | --- | --- | --- | --- | --- | --- |
| rust-book | 210 | 0.47 [-0.14, 0.87] | 4 | 0 | 5 | inconclusive |
| rust-reference | 130 | 0.97 [0.41, 1.00] | 1 | 0 | 3 | inconclusive |
| rmcp | 199 | 0.60 [0.33, 0.87] | 3 | 2 | 11 | supported |
| squad-dev | 200 | 0.43 [0.14, 0.93] | 4 | 0 | 4 | inconclusive |
| qasper-dev | 201 | 0.47 [0.20, 1.00] | 4 | 0 | 0 | inconclusive |
| cuad-test | 210 | 0.33 [0.07, 0.87] | 5 | 0 | 6 | inconclusive |

## rust-book

Questions: 210 (rust-template-300 (constructed): 119, rust-synth-300 (synthetic-retrieval-labelled): 33, rust-real-60 (human-labelled): 58).

| Configuration | Span gold recall@budget | Chunk gold recall@budget |
| --- | --- | --- |
| recursive-256 | 0.858 [0.810, 0.903] | 0.918 [0.880, 0.952] |
| recursive-256+context | 0.920 [0.882, 0.953] | 0.945 [0.914, 0.974] |
| fixed-256 | 0.869 [0.824, 0.912] | 0.900 [0.860, 0.938] |
| recursive-512 | 0.854 [0.805, 0.900] | 0.874 [0.829, 0.917] |
| semantic-256 | 0.839 [0.792, 0.883] | 0.924 [0.888, 0.957] |
| recursive-256 bge-base | 0.874 [0.829, 0.916] | 0.925 [0.889, 0.959] |

Flips: recursive-256 vs fixed-256; recursive-256 vs semantic-256; fixed-256 vs semantic-256; recursive-512 vs semantic-256.

Secondary comparisons (descriptive):

| Reference | Matching | Metric | n | τ | Flips | Significant flips |
| --- | --- | --- | --- | --- | --- | --- |
| recursive-256 | overlap | recall_at_budget | 210 | 0.47 [-0.14, 0.87] | 4 | 0 |
| recursive-256 | overlap | recall_at_5 | 210 | 0.87 [0.47, 1.00] | 1 | 0 |
| recursive-256 | overlap | mrr | 210 | 0.60 [0.47, 1.00] | 3 | 0 |
| recursive-256 | strict | recall_at_budget | 210 | 0.47 [-0.23, 0.69] | 4 | 2 |
| recursive-256 | strict | recall_at_5 | 210 | 0.60 [0.28, 0.73] | 3 | 2 |
| recursive-256 | strict | mrr | 210 | 0.47 [0.28, 0.73] | 4 | 2 |
| recursive-256+context | overlap | recall_at_5 | 210 | 0.87 [0.47, 1.00] | 1 | 0 |
| recursive-256+context | overlap | mrr | 210 | 0.60 [0.47, 1.00] | 3 | 0 |
| recursive-256+context | strict | recall_at_budget | 210 | 0.47 [-0.23, 0.69] | 4 | 2 |
| recursive-256+context | strict | recall_at_5 | 210 | 0.60 [0.28, 0.73] | 3 | 2 |
| recursive-256+context | strict | mrr | 210 | 0.47 [0.28, 0.73] | 4 | 2 |
| fixed-256 | overlap | recall_at_budget | 210 | 0.73 [-0.07, 0.87] | 2 | 0 |
| fixed-256 | overlap | recall_at_5 | 210 | 1.00 [0.47, 1.00] | 0 | 0 |
| fixed-256 | overlap | mrr | 210 | 1.00 [0.47, 1.00] | 0 | 0 |
| fixed-256 | strict | recall_at_budget | 210 | 0.36 [-0.35, 0.79] | 6 | 2 |
| fixed-256 | strict | recall_at_5 | 210 | 0.30 [-0.35, 0.60] | 7 | 4 |
| fixed-256 | strict | mrr | 210 | 0.28 [-0.35, 0.43] | 6 | 4 |
| recursive-512 | overlap | recall_at_budget | 210 | 0.33 [-0.20, 0.87] | 5 | 0 |
| recursive-512 | overlap | recall_at_5 | 210 | 0.87 [0.41, 1.00] | 1 | 0 |
| recursive-512 | overlap | mrr | 210 | 0.60 [0.47, 1.00] | 3 | 0 |
| recursive-512 | strict | recall_at_budget | 210 | -0.20 [-0.47, 0.47] | 9 | 3 |
| recursive-512 | strict | recall_at_5 | 210 | 0.60 [0.30, 0.77] | 5 | 2 |
| recursive-512 | strict | mrr | 210 | 0.14 [0.14, 0.69] | 7 | 3 |
| semantic-256 | overlap | recall_at_budget | 210 | 0.87 [0.20, 1.00] | 1 | 0 |
| semantic-256 | overlap | recall_at_5 | 210 | 1.00 [0.60, 1.00] | 0 | 0 |
| semantic-256 | overlap | mrr | 210 | 0.73 [0.60, 1.00] | 2 | 0 |
| semantic-256 | strict | recall_at_budget | 210 | -0.58 [-0.58, 0.35] | 15 | 5 |
| semantic-256 | strict | recall_at_5 | 210 | -0.58 [-0.58, -0.58] | 15 | 11 |
| semantic-256 | strict | mrr | 210 | -0.58 [-0.58, -0.58] | 15 | 11 |
| recursive-256 bge-base | overlap | recall_at_budget | 210 | 0.47 [-0.14, 0.87] | 4 | 0 |
| recursive-256 bge-base | overlap | recall_at_5 | 210 | 0.87 [0.47, 1.00] | 1 | 0 |
| recursive-256 bge-base | overlap | mrr | 210 | 0.60 [0.47, 1.00] | 3 | 0 |
| recursive-256 bge-base | strict | recall_at_budget | 210 | 0.47 [-0.23, 0.69] | 4 | 2 |
| recursive-256 bge-base | strict | recall_at_5 | 210 | 0.60 [0.28, 0.73] | 3 | 2 |
| recursive-256 bge-base | strict | mrr | 210 | 0.47 [0.28, 0.73] | 4 | 2 |

## rust-reference

Questions: 130 (rust-template-300 (constructed): 100, rust-synth-300 (synthetic-retrieval-labelled): 29, rust-real-60 (human-labelled): 1).

| Configuration | Span gold recall@budget | Chunk gold recall@budget |
| --- | --- | --- |
| recursive-256 | 0.965 [0.931, 0.992] | 0.965 [0.931, 0.992] |
| recursive-256+context | 0.949 [0.910, 0.985] | 0.962 [0.923, 0.992] |
| fixed-256 | 0.942 [0.900, 0.977] | 0.950 [0.912, 0.985] |
| recursive-512 | 0.914 [0.865, 0.960] | 0.915 [0.869, 0.962] |
| semantic-256 | 0.972 [0.942, 0.996] | 0.973 [0.942, 0.996] |
| recursive-256 bge-base | 0.962 [0.923, 0.992] | 0.962 [0.923, 0.992] |

Flips: recursive-256+context vs recursive-256 bge-base.

Secondary comparisons (descriptive):

| Reference | Matching | Metric | n | τ | Flips | Significant flips |
| --- | --- | --- | --- | --- | --- | --- |
| recursive-256 | overlap | recall_at_budget | 130 | 0.97 [0.41, 1.00] | 1 | 0 |
| recursive-256 | overlap | recall_at_5 | 130 | 0.55 [0.15, 1.00] | 4 | 0 |
| recursive-256 | overlap | mrr | 130 | 0.33 [0.07, 1.00] | 5 | 0 |
| recursive-256 | strict | recall_at_budget | 130 | 0.30 [0.00, 0.85] | 7 | 1 |
| recursive-256 | strict | recall_at_5 | 130 | -0.41 [-0.69, 0.69] | 11 | 0 |
| recursive-256 | strict | mrr | 130 | 0.83 [0.14, 0.97] | 2 | 0 |
| recursive-256+context | overlap | recall_at_5 | 130 | 0.55 [0.15, 1.00] | 4 | 0 |
| recursive-256+context | overlap | mrr | 130 | 0.33 [0.07, 1.00] | 5 | 0 |
| recursive-256+context | strict | recall_at_budget | 130 | 0.30 [0.00, 0.85] | 7 | 1 |
| recursive-256+context | strict | recall_at_5 | 130 | -0.41 [-0.69, 0.69] | 11 | 0 |
| recursive-256+context | strict | mrr | 130 | 0.83 [0.14, 0.97] | 2 | 0 |
| fixed-256 | overlap | recall_at_budget | 130 | 0.97 [0.08, 1.00] | 1 | 0 |
| fixed-256 | overlap | recall_at_5 | 130 | 0.55 [0.14, 1.00] | 4 | 0 |
| fixed-256 | overlap | mrr | 130 | 0.47 [0.07, 1.00] | 4 | 0 |
| fixed-256 | strict | recall_at_budget | 130 | -0.35 [-0.60, 0.24] | 14 | 3 |
| fixed-256 | strict | recall_at_5 | 130 | 0.35 [-0.60, 0.60] | 11 | 0 |
| fixed-256 | strict | mrr | 130 | -0.35 [-0.35, 0.58] | 14 | 4 |
| recursive-512 | overlap | recall_at_budget | 130 | 1.00 [0.31, 1.00] | 0 | 0 |
| recursive-512 | overlap | recall_at_5 | 130 | 0.45 [0.00, 1.00] | 6 | 0 |
| recursive-512 | overlap | mrr | 130 | 0.47 [0.07, 1.00] | 4 | 0 |
| recursive-512 | strict | recall_at_budget | 130 | 0.00 [-0.50, 0.29] | 9 | 3 |
| recursive-512 | strict | recall_at_5 | 130 | -0.08 [-0.73, 0.81] | 10 | 0 |
| recursive-512 | strict | mrr | 130 | 0.54 [-0.12, 0.86] | 6 | 0 |
| semantic-256 | overlap | recall_at_budget | 130 | 1.00 [0.67, 1.00] | 0 | 0 |
| semantic-256 | overlap | recall_at_5 | 130 | 0.55 [0.15, 1.00] | 4 | 0 |
| semantic-256 | overlap | mrr | 130 | 0.73 [0.33, 1.00] | 2 | 0 |
| semantic-256 | strict | recall_at_budget | 130 | 0.58 [-0.12, 0.65] | 10 | 2 |
| semantic-256 | strict | recall_at_5 | 130 | 0.12 [-0.60, 0.60] | 12 | 0 |
| semantic-256 | strict | mrr | 130 | -0.58 [-0.58, -0.58] | 15 | 4 |
| recursive-256 bge-base | overlap | recall_at_budget | 130 | 0.97 [0.41, 1.00] | 1 | 0 |
| recursive-256 bge-base | overlap | recall_at_5 | 130 | 0.55 [0.15, 1.00] | 4 | 0 |
| recursive-256 bge-base | overlap | mrr | 130 | 0.33 [0.07, 1.00] | 5 | 0 |
| recursive-256 bge-base | strict | recall_at_budget | 130 | 0.30 [0.00, 0.85] | 7 | 1 |
| recursive-256 bge-base | strict | recall_at_5 | 130 | -0.41 [-0.69, 0.69] | 11 | 0 |
| recursive-256 bge-base | strict | mrr | 130 | 0.83 [0.14, 0.97] | 2 | 0 |

## rmcp

Questions: 199 (rmcp-synth-300 (synthetic-retrieval-labelled): 199).

| Configuration | Span gold recall@budget | Chunk gold recall@budget |
| --- | --- | --- |
| code-256 | 0.705 [0.645, 0.763] | 0.702 [0.643, 0.760] |
| code-256+context | 0.766 [0.709, 0.819] | 0.769 [0.714, 0.822] |
| recursive-256+context | 0.803 [0.753, 0.850] | 0.828 [0.782, 0.873] |
| fixed-256 | 0.750 [0.695, 0.804] | 0.773 [0.722, 0.824] |
| recursive-512 | 0.636 [0.576, 0.697] | 0.645 [0.586, 0.705] |
| semantic-256 | 0.644 [0.583, 0.704] | 0.773 [0.721, 0.823] |

Flips: code-256 vs semantic-256; code-256+context vs fixed-256; code-256+context vs semantic-256.

Significant flips: code-256 vs semantic-256; code-256+context vs semantic-256.

Secondary comparisons (descriptive):

| Reference | Matching | Metric | n | τ | Flips | Significant flips |
| --- | --- | --- | --- | --- | --- | --- |
| code-256 | overlap | recall_at_budget | 199 | 0.60 [0.33, 0.87] | 3 | 2 |
| code-256 | overlap | recall_at_5 | 199 | 0.87 [0.60, 1.00] | 1 | 1 |
| code-256 | overlap | mrr | 199 | 1.00 [0.60, 1.00] | 0 | 0 |
| code-256 | strict | recall_at_budget | 199 | 0.28 [0.00, 0.45] | 6 | 4 |
| code-256 | strict | recall_at_5 | 199 | 0.00 [-0.15, 0.30] | 9 | 6 |
| code-256 | strict | mrr | 199 | 0.00 [0.00, 0.30] | 9 | 6 |
| code-256+context | overlap | recall_at_5 | 199 | 0.87 [0.60, 1.00] | 1 | 1 |
| code-256+context | overlap | mrr | 199 | 1.00 [0.60, 1.00] | 0 | 0 |
| code-256+context | strict | recall_at_budget | 199 | 0.28 [0.00, 0.45] | 6 | 4 |
| code-256+context | strict | recall_at_5 | 199 | 0.00 [-0.15, 0.30] | 9 | 6 |
| code-256+context | strict | mrr | 199 | 0.00 [0.00, 0.30] | 9 | 6 |
| recursive-256+context | overlap | recall_at_budget | 199 | 0.60 [0.20, 0.73] | 3 | 1 |
| recursive-256+context | overlap | recall_at_5 | 199 | 0.33 [0.07, 0.73] | 5 | 3 |
| recursive-256+context | overlap | mrr | 199 | 0.33 [0.20, 0.73] | 5 | 3 |
| recursive-256+context | strict | recall_at_budget | 199 | 0.75 [0.45, 0.89] | 4 | 2 |
| recursive-256+context | strict | recall_at_5 | 199 | 0.28 [0.00, 0.55] | 6 | 3 |
| recursive-256+context | strict | mrr | 199 | 0.14 [0.14, 0.69] | 7 | 4 |
| fixed-256 | overlap | recall_at_budget | 199 | 0.60 [0.07, 0.73] | 3 | 1 |
| fixed-256 | overlap | recall_at_5 | 199 | 0.33 [0.07, 0.73] | 5 | 3 |
| fixed-256 | overlap | mrr | 199 | 0.33 [0.20, 0.87] | 5 | 3 |
| fixed-256 | strict | recall_at_budget | 199 | 0.12 [-0.12, 0.35] | 12 | 9 |
| fixed-256 | strict | recall_at_5 | 199 | 0.35 [-0.12, 0.58] | 11 | 9 |
| fixed-256 | strict | mrr | 199 | 0.35 [-0.12, 0.35] | 11 | 10 |
| recursive-512 | overlap | recall_at_budget | 199 | 0.47 [-0.07, 0.60] | 4 | 2 |
| recursive-512 | overlap | recall_at_5 | 199 | 0.33 [-0.07, 0.73] | 5 | 3 |
| recursive-512 | overlap | mrr | 199 | 0.20 [0.07, 0.73] | 6 | 3 |
| recursive-512 | strict | recall_at_budget | 199 | -0.09 [-0.58, 0.09] | 11 | 8 |
| recursive-512 | strict | recall_at_5 | 199 | 0.43 [-0.12, 0.60] | 8 | 6 |
| recursive-512 | strict | mrr | 199 | 0.43 [-0.12, 0.60] | 8 | 6 |
| semantic-256 | overlap | recall_at_budget | 199 | 0.87 [0.73, 1.00] | 1 | 0 |
| semantic-256 | overlap | recall_at_5 | 199 | 0.87 [0.60, 1.00] | 1 | 0 |
| semantic-256 | overlap | mrr | 199 | 0.73 [0.60, 1.00] | 2 | 0 |
| semantic-256 | strict | recall_at_budget | 199 | -0.35 [-0.58, -0.35] | 14 | 11 |
| semantic-256 | strict | recall_at_5 | 199 | -0.58 [-0.58, -0.58] | 15 | 11 |
| semantic-256 | strict | mrr | 199 | -0.58 [-0.58, -0.58] | 15 | 12 |

## squad-dev

Questions: 200 (squad-dev-200 (human-labelled): 200).

| Configuration | Span gold recall@budget | Chunk gold recall@budget |
| --- | --- | --- |
| recursive-256+context | 0.990 [0.975, 1.000] | 0.990 [0.975, 1.000] |
| recursive-256 | 0.985 [0.965, 1.000] | 0.985 [0.965, 1.000] |
| fixed-256 | 0.965 [0.935, 0.990] | 0.980 [0.960, 0.995] |
| recursive-512 | 0.920 [0.880, 0.955] | 0.935 [0.900, 0.965] |
| semantic-256 | 0.963 [0.935, 0.985] | 0.998 [0.993, 1.000] |
| recursive-256 bge-base | 0.990 [0.975, 1.000] | 0.990 [0.975, 1.000] |

Flips: recursive-256+context vs semantic-256; recursive-256 vs semantic-256; fixed-256 vs semantic-256; semantic-256 vs recursive-256 bge-base.

Secondary comparisons (descriptive):

| Reference | Matching | Metric | n | τ | Flips | Significant flips |
| --- | --- | --- | --- | --- | --- | --- |
| recursive-256+context | overlap | recall_at_5 | 200 | 0.67 [-0.08, 0.96] | 4 | 0 |
| recursive-256+context | overlap | mrr | 200 | 0.60 [0.07, 1.00] | 3 | 0 |
| recursive-256+context | strict | recall_at_budget | 200 | 0.50 [0.39, 0.85] | 5 | 1 |
| recursive-256+context | strict | recall_at_5 | 200 | 0.54 [-0.15, 0.71] | 6 | 0 |
| recursive-256+context | strict | mrr | 200 | 0.83 [0.14, 0.97] | 2 | 0 |
| recursive-256 | overlap | recall_at_budget | 200 | 0.43 [0.14, 0.93] | 4 | 0 |
| recursive-256 | overlap | recall_at_5 | 200 | 0.67 [-0.08, 0.96] | 4 | 0 |
| recursive-256 | overlap | mrr | 200 | 0.60 [0.07, 1.00] | 3 | 0 |
| recursive-256 | strict | recall_at_budget | 200 | 0.50 [0.39, 0.85] | 5 | 1 |
| recursive-256 | strict | recall_at_5 | 200 | 0.54 [-0.15, 0.71] | 6 | 0 |
| recursive-256 | strict | mrr | 200 | 0.83 [0.14, 0.97] | 2 | 0 |
| fixed-256 | overlap | recall_at_budget | 200 | 0.50 [0.21, 0.96] | 5 | 0 |
| fixed-256 | overlap | recall_at_5 | 200 | 0.67 [0.00, 0.97] | 5 | 0 |
| fixed-256 | overlap | mrr | 200 | 0.33 [-0.07, 1.00] | 5 | 0 |
| fixed-256 | strict | recall_at_budget | 200 | -0.12 [-0.39, -0.12] | 12 | 3 |
| fixed-256 | strict | recall_at_5 | 200 | 0.13 [-0.36, 0.62] | 12 | 0 |
| fixed-256 | strict | mrr | 200 | -0.12 [-0.58, 0.58] | 13 | 2 |
| recursive-512 | overlap | recall_at_budget | 200 | 0.41 [0.14, 0.78] | 5 | 0 |
| recursive-512 | overlap | recall_at_5 | 200 | 0.78 [0.00, 0.97] | 5 | 0 |
| recursive-512 | overlap | mrr | 200 | 0.60 [-0.07, 1.00] | 3 | 0 |
| recursive-512 | strict | recall_at_budget | 200 | 0.07 [-0.37, 0.28] | 8 | 4 |
| recursive-512 | strict | recall_at_5 | 200 | -0.67 [-0.67, 0.35] | 11 | 0 |
| recursive-512 | strict | mrr | 200 | -0.77 [-0.77, -0.09] | 15 | 2 |
| semantic-256 | overlap | recall_at_budget | 200 | 1.00 [0.86, 1.00] | 0 | 0 |
| semantic-256 | overlap | recall_at_5 | 200 | 0.88 [0.67, 1.00] | 3 | 0 |
| semantic-256 | overlap | mrr | 200 | 0.87 [0.20, 1.00] | 1 | 0 |
| semantic-256 | strict | recall_at_budget | 200 | 0.15 [-0.36, 0.52] | 8 | 1 |
| semantic-256 | strict | recall_at_5 | 200 | -0.17 [-0.83, 0.09] | 10 | 0 |
| semantic-256 | strict | mrr | 200 | 0.15 [-0.60, 0.70] | 8 | 0 |
| recursive-256 bge-base | overlap | recall_at_budget | 200 | 0.43 [0.14, 0.93] | 4 | 0 |
| recursive-256 bge-base | overlap | recall_at_5 | 200 | 0.67 [-0.08, 0.96] | 4 | 0 |
| recursive-256 bge-base | overlap | mrr | 200 | 0.60 [0.07, 1.00] | 3 | 0 |
| recursive-256 bge-base | strict | recall_at_budget | 200 | 0.50 [0.39, 0.85] | 5 | 1 |
| recursive-256 bge-base | strict | recall_at_5 | 200 | 0.54 [-0.15, 0.71] | 6 | 0 |
| recursive-256 bge-base | strict | mrr | 200 | 0.83 [0.14, 0.97] | 2 | 0 |

## qasper-dev

Questions: 201 (qasper-dev-200 (human-labelled): 201).

| Configuration | Span gold recall@budget | Chunk gold recall@budget |
| --- | --- | --- |
| recursive-256+context | 0.409 [0.346, 0.472] | 0.476 [0.410, 0.539] |
| recursive-256 | 0.387 [0.325, 0.450] | 0.460 [0.396, 0.523] |
| fixed-256 | 0.359 [0.297, 0.420] | 0.411 [0.347, 0.475] |
| recursive-512 | 0.348 [0.285, 0.411] | 0.402 [0.338, 0.466] |
| semantic-256 | 0.386 [0.326, 0.448] | 0.491 [0.428, 0.553] |
| recursive-256 bge-base | 0.391 [0.328, 0.453] | 0.476 [0.411, 0.541] |

Flips: recursive-256+context vs semantic-256; recursive-256+context vs recursive-256 bge-base; recursive-256 vs semantic-256; semantic-256 vs recursive-256 bge-base.

Secondary comparisons (descriptive):

| Reference | Matching | Metric | n | τ | Flips | Significant flips |
| --- | --- | --- | --- | --- | --- | --- |
| recursive-256+context | overlap | recall_at_5 | 201 | 0.73 [0.33, 1.00] | 2 | 0 |
| recursive-256+context | overlap | mrr | 201 | 0.47 [-0.07, 1.00] | 4 | 0 |
| recursive-256+context | strict | recall_at_budget | 201 | 0.75 [0.00, 0.89] | 4 | 0 |
| recursive-256+context | strict | recall_at_5 | 201 | 0.45 [-0.15, 0.45] | 6 | 5 |
| recursive-256+context | strict | mrr | 201 | 0.00 [-0.30, 0.60] | 9 | 0 |
| recursive-256 | overlap | recall_at_budget | 201 | 0.47 [0.20, 1.00] | 4 | 0 |
| recursive-256 | overlap | recall_at_5 | 201 | 0.73 [0.33, 1.00] | 2 | 0 |
| recursive-256 | overlap | mrr | 201 | 0.47 [-0.07, 1.00] | 4 | 0 |
| recursive-256 | strict | recall_at_budget | 201 | 0.75 [0.00, 0.89] | 4 | 0 |
| recursive-256 | strict | recall_at_5 | 201 | 0.45 [-0.15, 0.45] | 6 | 5 |
| recursive-256 | strict | mrr | 201 | 0.00 [-0.30, 0.60] | 9 | 0 |
| fixed-256 | overlap | recall_at_budget | 201 | 0.47 [-0.07, 0.87] | 4 | 0 |
| fixed-256 | overlap | recall_at_5 | 201 | 0.47 [-0.07, 0.87] | 4 | 0 |
| fixed-256 | overlap | mrr | 201 | 0.47 [0.07, 1.00] | 4 | 0 |
| fixed-256 | strict | recall_at_budget | 201 | -0.35 [-0.58, 0.12] | 14 | 0 |
| fixed-256 | strict | recall_at_5 | 201 | -0.35 [-0.58, 0.35] | 14 | 8 |
| fixed-256 | strict | mrr | 201 | 0.35 [-0.12, 0.58] | 11 | 0 |
| recursive-512 | overlap | recall_at_budget | 201 | 0.47 [0.07, 0.87] | 4 | 0 |
| recursive-512 | overlap | recall_at_5 | 201 | 0.47 [-0.07, 0.87] | 4 | 1 |
| recursive-512 | overlap | mrr | 201 | 0.47 [-0.20, 0.87] | 4 | 0 |
| recursive-512 | strict | recall_at_budget | 201 | -0.09 [-0.58, 0.26] | 11 | 0 |
| recursive-512 | strict | recall_at_5 | 201 | 0.58 [0.58, 0.58] | 10 | 3 |
| recursive-512 | strict | mrr | 201 | 0.58 [-0.35, 0.58] | 10 | 0 |
| semantic-256 | overlap | recall_at_budget | 201 | 0.73 [0.07, 0.87] | 2 | 0 |
| semantic-256 | overlap | recall_at_5 | 201 | 0.87 [0.47, 1.00] | 1 | 0 |
| semantic-256 | overlap | mrr | 201 | 0.87 [0.33, 1.00] | 1 | 0 |
| semantic-256 | strict | recall_at_budget | 201 | -0.12 [-0.58, 0.58] | 13 | 0 |
| semantic-256 | strict | recall_at_5 | 201 | -0.58 [-0.58, -0.35] | 15 | 8 |
| semantic-256 | strict | mrr | 201 | -0.58 [-0.58, -0.12] | 15 | 0 |
| recursive-256 bge-base | overlap | recall_at_budget | 201 | 0.47 [0.20, 1.00] | 4 | 0 |
| recursive-256 bge-base | overlap | recall_at_5 | 201 | 0.73 [0.33, 1.00] | 2 | 0 |
| recursive-256 bge-base | overlap | mrr | 201 | 0.47 [-0.07, 1.00] | 4 | 0 |
| recursive-256 bge-base | strict | recall_at_budget | 201 | 0.75 [0.00, 0.89] | 4 | 0 |
| recursive-256 bge-base | strict | recall_at_5 | 201 | 0.45 [-0.15, 0.45] | 6 | 5 |
| recursive-256 bge-base | strict | mrr | 201 | 0.00 [-0.30, 0.60] | 9 | 0 |

## cuad-test

Questions: 210 (cuad-test-200 (human-labelled): 210).

| Configuration | Span gold recall@budget | Chunk gold recall@budget |
| --- | --- | --- |
| recursive-256+context | 0.706 [0.647, 0.763] | 0.795 [0.741, 0.845] |
| recursive-256 | 0.473 [0.411, 0.538] | 0.590 [0.526, 0.654] |
| fixed-256 | 0.504 [0.441, 0.569] | 0.584 [0.521, 0.648] |
| recursive-512 | 0.508 [0.444, 0.571] | 0.551 [0.486, 0.614] |
| semantic-256 | 0.495 [0.431, 0.559] | 0.590 [0.528, 0.650] |
| recursive-256 bge-base | 0.528 [0.465, 0.593] | 0.634 [0.572, 0.696] |

Flips: recursive-256 vs fixed-256; recursive-256 vs recursive-512; fixed-256 vs recursive-512; fixed-256 vs semantic-256; recursive-512 vs semantic-256.

Secondary comparisons (descriptive):

| Reference | Matching | Metric | n | τ | Flips | Significant flips |
| --- | --- | --- | --- | --- | --- | --- |
| recursive-256+context | overlap | recall_at_5 | 210 | 0.73 [0.47, 1.00] | 2 | 0 |
| recursive-256+context | overlap | mrr | 210 | 0.60 [0.47, 1.00] | 3 | 0 |
| recursive-256+context | strict | recall_at_budget | 210 | 0.07 [-0.33, 0.47] | 7 | 2 |
| recursive-256+context | strict | recall_at_5 | 210 | 0.20 [0.07, 0.47] | 6 | 4 |
| recursive-256+context | strict | mrr | 210 | 0.20 [0.14, 0.55] | 6 | 4 |
| recursive-256 | overlap | recall_at_budget | 210 | 0.33 [0.07, 0.87] | 5 | 0 |
| recursive-256 | overlap | recall_at_5 | 210 | 0.73 [0.47, 1.00] | 2 | 0 |
| recursive-256 | overlap | mrr | 210 | 0.60 [0.47, 1.00] | 3 | 0 |
| recursive-256 | strict | recall_at_budget | 210 | 0.07 [-0.33, 0.47] | 7 | 2 |
| recursive-256 | strict | recall_at_5 | 210 | 0.20 [0.07, 0.47] | 6 | 4 |
| recursive-256 | strict | mrr | 210 | 0.20 [0.14, 0.55] | 6 | 4 |
| fixed-256 | overlap | recall_at_budget | 210 | 0.33 [0.20, 0.87] | 5 | 0 |
| fixed-256 | overlap | recall_at_5 | 210 | 0.87 [0.60, 1.00] | 1 | 0 |
| fixed-256 | overlap | mrr | 210 | 0.60 [0.47, 1.00] | 3 | 0 |
| fixed-256 | strict | recall_at_budget | 210 | -0.12 [-0.58, 0.35] | 13 | 6 |
| fixed-256 | strict | recall_at_5 | 210 | 0.12 [-0.35, 0.12] | 12 | 10 |
| fixed-256 | strict | mrr | 210 | 0.12 [-0.35, 0.12] | 12 | 11 |
| recursive-512 | overlap | recall_at_budget | 210 | 0.47 [0.07, 0.87] | 4 | 0 |
| recursive-512 | overlap | recall_at_5 | 210 | 0.73 [0.47, 1.00] | 2 | 0 |
| recursive-512 | overlap | mrr | 210 | 0.60 [0.33, 1.00] | 3 | 0 |
| recursive-512 | strict | recall_at_budget | 210 | 0.21 [-0.41, 0.55] | 7 | 3 |
| recursive-512 | strict | recall_at_5 | 210 | 0.39 [0.35, 0.70] | 7 | 3 |
| recursive-512 | strict | mrr | 210 | 0.28 [0.09, 0.69] | 6 | 3 |
| semantic-256 | overlap | recall_at_budget | 210 | 0.60 [0.20, 1.00] | 3 | 0 |
| semantic-256 | overlap | recall_at_5 | 210 | 1.00 [0.60, 1.00] | 0 | 0 |
| semantic-256 | overlap | mrr | 210 | 0.60 [0.60, 1.00] | 3 | 0 |
| semantic-256 | strict | recall_at_budget | 210 | -0.15 [-0.60, 0.60] | 10 | 2 |
| semantic-256 | strict | recall_at_5 | 210 | -0.41 [-0.55, -0.07] | 11 | 8 |
| semantic-256 | strict | mrr | 210 | -0.41 [-0.55, 0.00] | 11 | 8 |
| recursive-256 bge-base | overlap | recall_at_budget | 210 | 0.33 [0.07, 0.87] | 5 | 0 |
| recursive-256 bge-base | overlap | recall_at_5 | 210 | 0.73 [0.47, 1.00] | 2 | 0 |
| recursive-256 bge-base | overlap | mrr | 210 | 0.60 [0.47, 1.00] | 3 | 0 |
| recursive-256 bge-base | strict | recall_at_budget | 210 | 0.07 [-0.33, 0.47] | 7 | 2 |
| recursive-256 bge-base | strict | recall_at_5 | 210 | 0.20 [0.07, 0.47] | 6 | 4 |
| recursive-256 bge-base | strict | mrr | 210 | 0.20 [0.14, 0.55] | 6 | 4 |

## Other scoring rules on the same retrievals (Task 4b)

Top 5 ranked chunks, characters for tokens; τ and flips are against span recall@5. Pre-registration: `docs/prereg/2026-11-20-chunk-eval-methods.md`.

| Corpus | Rule | n | τ | Flips of 15 | Significant flips |
| --- | --- | --- | --- | --- | --- |
| rust-book | chroma_recall | 210 | 1.00 [1.00, 1.00] | 0 | 0 |
| rust-book | chroma_precision | 210 | -0.20 [-0.47, -0.07] | 9 | 8 |
| rust-book | chroma_iou | 210 | -0.20 [-0.47, -0.07] | 9 | 8 |
| rust-book | raglign_hit_at_5 | 210 | 0.87 [0.79, 1.00] | 1 | 0 |
| rust-book | chunk_id_hit_at_5 | 210 | 0.60 [0.28, 0.73] | 3 | 2 |
| rust-reference | chroma_recall | 130 | 1.00 [1.00, 1.00] | 0 | 0 |
| rust-reference | chroma_precision | 130 | -0.33 [-0.83, 0.60] | 10 | 0 |
| rust-reference | chroma_iou | 130 | -0.33 [-0.83, 0.60] | 10 | 0 |
| rust-reference | raglign_hit_at_5 | 130 | 0.86 [0.43, 1.00] | 4 | 0 |
| rust-reference | chunk_id_hit_at_5 | 130 | -0.36 [-0.67, 0.74] | 11 | 0 |
| rmcp | chroma_recall | 199 | 1.00 [1.00, 1.00] | 0 | 0 |
| rmcp | chroma_precision | 199 | -0.47 [-0.60, -0.20] | 11 | 9 |
| rmcp | chroma_iou | 199 | -0.47 [-0.60, -0.20] | 11 | 9 |
| rmcp | raglign_hit_at_5 | 199 | 1.00 [0.73, 1.00] | 0 | 0 |
| rmcp | chunk_id_hit_at_5 | 199 | 0.00 [-0.15, 0.30] | 9 | 6 |
| squad-dev | chroma_recall | 200 | 1.00 [1.00, 1.00] | 0 | 0 |
| squad-dev | chroma_precision | 200 | 0.15 [-0.60, 0.33] | 8 | 0 |
| squad-dev | chroma_iou | 200 | 0.15 [-0.60, 0.33] | 8 | 0 |
| squad-dev | raglign_hit_at_5 | 200 | 1.00 [1.00, 1.00] | 0 | 0 |
| squad-dev | chunk_id_hit_at_5 | 200 | 0.56 [-0.08, 0.77] | 5 | 0 |
| qasper-dev | chroma_recall | 201 | 1.00 [1.00, 1.00] | 0 | 0 |
| qasper-dev | chroma_precision | 201 | -0.60 [-0.87, 0.20] | 12 | 8 |
| qasper-dev | chroma_iou | 201 | -0.33 [-0.73, 0.20] | 10 | 6 |
| qasper-dev | raglign_hit_at_5 | 201 | 0.73 [0.45, 1.00] | 2 | 0 |
| qasper-dev | chunk_id_hit_at_5 | 201 | 0.23 [-0.23, 0.45] | 8 | 5 |
| cuad-test | chroma_recall | 210 | 1.00 [1.00, 1.00] | 0 | 0 |
| cuad-test | chroma_precision | 210 | -0.20 [-0.33, 0.07] | 9 | 7 |
| cuad-test | chroma_iou | 210 | -0.20 [-0.33, 0.20] | 9 | 7 |
| cuad-test | raglign_hit_at_5 | 210 | 1.00 [0.73, 1.00] | 0 | 0 |
| cuad-test | chunk_id_hit_at_5 | 210 | 0.20 [0.07, 0.47] | 6 | 4 |

Rule means, rust-book:

| Configuration | chroma_recall | chroma_precision | chroma_iou | raglign_hit_at_5 | chunk_id_hit_at_5 |
| --- | --- | --- | --- | --- | --- |
| recursive-256 | 0.814 [0.759, 0.863] | 0.019 [0.017, 0.022] | 0.019 [0.017, 0.022] | 0.824 [0.771, 0.871] | 0.829 [0.776, 0.876] |
| recursive-256+context | 0.884 [0.840, 0.924] | 0.021 [0.018, 0.023] | 0.021 [0.018, 0.023] | 0.895 [0.852, 0.933] | 0.900 [0.857, 0.938] |
| fixed-256 | 0.813 [0.760, 0.863] | 0.015 [0.014, 0.018] | 0.015 [0.014, 0.017] | 0.833 [0.781, 0.881] | 0.005 [0.000, 0.014] |
| recursive-512 | 0.866 [0.819, 0.909] | 0.011 [0.009, 0.012] | 0.011 [0.009, 0.012] | 0.881 [0.833, 0.924] | 0.014 [0.000, 0.033] |
| semantic-256 | 0.690 [0.629, 0.749] | 0.034 [0.029, 0.038] | 0.033 [0.029, 0.038] | 0.714 [0.652, 0.776] | 0.000 [0.000, 0.000] |
| recursive-256 bge-base | 0.799 [0.745, 0.851] | 0.018 [0.016, 0.021] | 0.018 [0.016, 0.021] | 0.814 [0.762, 0.867] | 0.814 [0.762, 0.867] |

Rule means, rust-reference:

| Configuration | chroma_recall | chroma_precision | chroma_iou | raglign_hit_at_5 | chunk_id_hit_at_5 |
| --- | --- | --- | --- | --- | --- |
| recursive-256 | 0.925 [0.878, 0.968] | 0.023 [0.021, 0.025] | 0.023 [0.021, 0.025] | 0.931 [0.885, 0.969] | 0.931 [0.885, 0.969] |
| recursive-256+context | 0.925 [0.879, 0.969] | 0.024 [0.022, 0.027] | 0.024 [0.022, 0.027] | 0.931 [0.885, 0.969] | 0.931 [0.885, 0.969] |
| fixed-256 | 0.934 [0.888, 0.972] | 0.020 [0.018, 0.022] | 0.020 [0.018, 0.022] | 0.938 [0.892, 0.977] | 0.008 [0.000, 0.023] |
| recursive-512 | 0.937 [0.892, 0.976] | 0.013 [0.012, 0.014] | 0.013 [0.012, 0.014] | 0.938 [0.892, 0.977] | 0.023 [0.000, 0.054] |
| semantic-256 | 0.926 [0.880, 0.967] | 0.031 [0.029, 0.034] | 0.031 [0.029, 0.034] | 0.931 [0.885, 0.969] | 0.008 [0.000, 0.023] |
| recursive-256 bge-base | 0.923 [0.877, 0.969] | 0.024 [0.022, 0.026] | 0.024 [0.022, 0.026] | 0.923 [0.877, 0.969] | 0.923 [0.877, 0.969] |

Rule means, rmcp:

| Configuration | chroma_recall | chroma_precision | chroma_iou | raglign_hit_at_5 | chunk_id_hit_at_5 |
| --- | --- | --- | --- | --- | --- |
| code-256 | 0.580 [0.515, 0.645] | 0.015 [0.013, 0.018] | 0.015 [0.013, 0.018] | 0.628 [0.563, 0.693] | 0.628 [0.563, 0.693] |
| code-256+context | 0.643 [0.581, 0.704] | 0.018 [0.016, 0.021] | 0.018 [0.016, 0.021] | 0.698 [0.633, 0.764] | 0.698 [0.633, 0.764] |
| recursive-256+context | 0.708 [0.651, 0.763] | 0.014 [0.012, 0.016] | 0.014 [0.012, 0.016] | 0.789 [0.729, 0.844] | 0.040 [0.015, 0.070] |
| fixed-256 | 0.685 [0.626, 0.743] | 0.012 [0.010, 0.013] | 0.012 [0.010, 0.013] | 0.749 [0.688, 0.809] | 0.000 [0.000, 0.000] |
| recursive-512 | 0.651 [0.591, 0.711] | 0.006 [0.006, 0.007] | 0.006 [0.006, 0.007] | 0.724 [0.663, 0.784] | 0.000 [0.000, 0.000] |
| semantic-256 | 0.449 [0.385, 0.515] | 0.040 [0.032, 0.048] | 0.040 [0.032, 0.048] | 0.497 [0.427, 0.568] | 0.000 [0.000, 0.000] |

Rule means, squad-dev:

| Configuration | chroma_recall | chroma_precision | chroma_iou | raglign_hit_at_5 | chunk_id_hit_at_5 |
| --- | --- | --- | --- | --- | --- |
| recursive-256+context | 0.955 [0.925, 0.980] | 0.004 [0.003, 0.004] | 0.004 [0.003, 0.004] | 0.955 [0.925, 0.980] | 0.955 [0.925, 0.980] |
| recursive-256 | 0.960 [0.930, 0.985] | 0.004 [0.003, 0.004] | 0.004 [0.003, 0.004] | 0.960 [0.930, 0.985] | 0.960 [0.930, 0.985] |
| fixed-256 | 0.955 [0.925, 0.980] | 0.003 [0.002, 0.003] | 0.003 [0.002, 0.003] | 0.955 [0.925, 0.980] | 0.000 [0.000, 0.000] |
| recursive-512 | 0.945 [0.910, 0.975] | 0.002 [0.001, 0.002] | 0.002 [0.001, 0.002] | 0.945 [0.910, 0.975] | 0.000 [0.000, 0.000] |
| semantic-256 | 0.915 [0.875, 0.950] | 0.004 [0.004, 0.005] | 0.004 [0.004, 0.005] | 0.915 [0.875, 0.950] | 0.015 [0.000, 0.035] |
| recursive-256 bge-base | 0.955 [0.925, 0.980] | 0.004 [0.003, 0.004] | 0.004 [0.003, 0.004] | 0.955 [0.925, 0.980] | 0.955 [0.925, 0.980] |

Rule means, qasper-dev:

| Configuration | chroma_recall | chroma_precision | chroma_iou | raglign_hit_at_5 | chunk_id_hit_at_5 |
| --- | --- | --- | --- | --- | --- |
| recursive-256+context | 0.305 [0.247, 0.365] | 0.051 [0.041, 0.063] | 0.049 [0.038, 0.059] | 0.348 [0.284, 0.413] | 0.383 [0.313, 0.453] |
| recursive-256 | 0.308 [0.250, 0.369] | 0.050 [0.040, 0.061] | 0.048 [0.038, 0.058] | 0.353 [0.289, 0.418] | 0.378 [0.313, 0.443] |
| fixed-256 | 0.296 [0.238, 0.353] | 0.039 [0.031, 0.047] | 0.037 [0.029, 0.045] | 0.338 [0.274, 0.403] | 0.000 [0.000, 0.000] |
| recursive-512 | 0.371 [0.306, 0.437] | 0.031 [0.024, 0.038] | 0.030 [0.024, 0.037] | 0.403 [0.333, 0.473] | 0.000 [0.000, 0.000] |
| semantic-256 | 0.254 [0.201, 0.309] | 0.053 [0.041, 0.066] | 0.047 [0.037, 0.058] | 0.294 [0.234, 0.358] | 0.000 [0.000, 0.000] |
| recursive-256 bge-base | 0.309 [0.252, 0.368] | 0.049 [0.039, 0.060] | 0.047 [0.037, 0.057] | 0.343 [0.279, 0.408] | 0.383 [0.318, 0.448] |

Rule means, cuad-test:

| Configuration | chroma_recall | chroma_precision | chroma_iou | raglign_hit_at_5 | chunk_id_hit_at_5 |
| --- | --- | --- | --- | --- | --- |
| recursive-256+context | 0.587 [0.525, 0.648] | 0.047 [0.037, 0.058] | 0.045 [0.036, 0.055] | 0.652 [0.586, 0.714] | 0.671 [0.605, 0.733] |
| recursive-256 | 0.415 [0.354, 0.479] | 0.028 [0.021, 0.036] | 0.026 [0.020, 0.034] | 0.471 [0.405, 0.543] | 0.495 [0.429, 0.567] |
| fixed-256 | 0.448 [0.387, 0.512] | 0.025 [0.019, 0.031] | 0.023 [0.018, 0.029] | 0.524 [0.457, 0.590] | 0.000 [0.000, 0.000] |
| recursive-512 | 0.539 [0.474, 0.602] | 0.022 [0.016, 0.028] | 0.021 [0.016, 0.028] | 0.590 [0.524, 0.657] | 0.010 [0.000, 0.024] |
| semantic-256 | 0.361 [0.300, 0.422] | 0.034 [0.025, 0.044] | 0.031 [0.024, 0.040] | 0.424 [0.357, 0.490] | 0.024 [0.005, 0.048] |
| recursive-256 bge-base | 0.441 [0.379, 0.506] | 0.028 [0.021, 0.036] | 0.027 [0.020, 0.034] | 0.505 [0.438, 0.572] | 0.529 [0.462, 0.600] |

## Public datasets

**squad-dev**: Rajpurkar, Zhang, Lopyrev and Liang. SQuAD: 100,000+ Questions for Machine Comprehension of Text. EMNLP 2016. Licence CC BY-SA 4.0; https://rajpurkar.github.io/SQuAD-explorer/dataset/dev-v1.1.json (sha256 `95aa6a52d5d6a735563366753ca50492a658031da74f301ac5238b03966972c9`).
- SQuAD questions were written by crowd workers looking at the paragraph, so they reuse its wording; retrieval is easier than for real search queries.

**qasper-dev**: Dasigi, Lo, Beltagy, Cohan, Smith and Gardner. A Dataset of Information-Seeking Questions and Answers Anchored in Research Papers. NAACL 2021. Licence CC BY 4.0; https://qasper-dataset.s3.us-west-2.amazonaws.com/qasper-train-dev-v0.3.tgz (sha256 `a28fdf966db827bcee3d873107d6b6669864fb7ca8fbf73a192f5e39191bdb5a`).
- QASPER gold is the annotators' evidence paragraphs, not a short answer; questions with no text evidence are skipped.

**cuad-test**: Hendrycks, Burns, Chen and Ball. CUAD: An Expert-Annotated NLP Dataset for Legal Contract Review. NeurIPS Datasets and Benchmarks 2021. Licence CC BY 4.0; https://github.com/TheAtticusProject/cuad/raw/main/data.zip (sha256 `f8161d18bea4e9c05e78fa6dda61c19c846fb8087ea969c172753bc2f45b999a`).
- CUAD labels are clause spans for a clause category, not answers to a question; the question text is constructed from the category and the contract title.

