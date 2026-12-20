# Clean multi-hop training data (grounding stage 8)

Status, 2026-12-14: **closed, neither fine-tuned model is kept.** The first two builds failed the label check (`docs/prereg/2026-12-08-grounding-s8-finetune.md`, `2026-12-09-grounding-s8-label-gate.md`). A third, with filtered deletion negatives, passed it (`2026-12-10-grounding-s8-variant-b.md`); both models were trained and failed the keep rule (`benchmarks/results/aggrefact-2026-12-14-s8-variant-b.md`). The shipped verifier is unchanged.

## Sources and licences

| source | use | licence | version used |
| --- | --- | --- | --- |
| Rust Book, Rust Reference | documents | MIT or Apache-2.0 | `c976903`, `8ae7bb4` |
| rmcp | documents | Apache-2.0 code, CC-BY-4.0 docs | `e569cfb` |
| English Wikinews | documents | CC BY 4.0 after 2024-12-16, CC BY 2.5 from 2005-09-25, public domain before (`Wikinews:Copyright`, read 2026-12-08) | dump of 2026-12-01 |
| `Qwen/Qwen3-8B` | generator of the first build | Apache-2.0 on the model card | `b968826` |

Also used in training: SNLI (CC BY-SA 4.0), MultiNLI (mostly OANC) and the `cross-encoder/nli-deberta-v3-small` and `-xsmall` checkpoints (Apache-2.0), all as in ADR 0019. The trained models are not published.

Excluded: ANLI, WiCE, tasksource, FactCG, MiniCheck and Bespoke data, Wikipedia, and every AggreFact split.

## Results of the label check

The check allows at most 1 wrong label in 200 sampled items. It was done by the model-building session, not by an independent human.

| build | items | what failed |
| --- | --- | --- |
| generator writes a claim over a chain of facts (`generate.py`) | 11447 | positives that misread the passage: two in the first 16 items read |
| program joins sentences of the passage (`extractive.py`) | 13815 | deletion negatives still supported by a paraphrase that stays: two in 100 negatives read |

## Files

- `negatives.py`: deletion and number-swap negatives.
- `generate.py`, `extractive.py`: the two builds.
- `filter.py`: the NLI and embedding filters on deletion negatives.
- `train.py`: fine-tuning and INT8 export.
- `kaggle_push.py`: writes a private GPU kernel folder for `kaggle kernels push`.
- `benchmarks/aggrefact/finetuned.py`: the dev comparison of the keep rule. It needs `probe@` shards.

Generated text is not committed.

## Beat-the-market stages (`btm/`)

Status, 2026-12-15: B2 has run at small, base and ModernBERT-base size ([results](../results/btm-b2-runs.md)); the large size is still to run. B3 passed P-B3 with 18,796 items ([results](../results/btm-b3-data.md)). B4 has not run. The sections above describe the earlier stage 8 plan and its status on 2026-12-08.

| script | does |
| --- | --- |
| `generate.py`, `documents.py` | B3 documents and items |
| `label.py` | blind label sheet, redesign filter, P-B3 verdict |
| `teacher.py` | Decido-1 labels for arm T |
| `train_b2.py`, `student.py` | B2 and B4 teacher training, INT8 export |
| `push.py` | writes a Kaggle kernel folder from a script |
| `fetch_checkpoint.py` | reads private checkpoints for the `aggrefact` workflow |
| `score_b2.py`, `floors.py`, `parity.py` | dev-B scores, floor checks, parity |

`train_b2.py` queues the label-flip runs first. A Kaggle batch job that is cut off is treated as saving nothing, so a job is pushed only when its estimate leaves a fifth of the weekly quota unused, and split otherwise.
