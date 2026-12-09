# Clean multi-hop training data (grounding stage 8)

Status, 2026-12-09: **data built twice, both builds failed the label check, no model trained.** The shipped verifier is unchanged. Rule and results: `docs/prereg/2026-12-08-grounding-s8-finetune.md`. A looser 2% rule was then checked on a fresh sample of the program build and also failed, 6 of 200 wrong: `docs/prereg/2026-12-09-grounding-s8-label-gate.md`.

## Sources and licences

| source | use | licence | version used |
| --- | --- | --- | --- |
| Rust Book, Rust Reference | documents | MIT or Apache-2.0 | `c976903`, `8ae7bb4` |
| rmcp | documents | Apache-2.0 code, CC-BY-4.0 docs | `e569cfb` |
| English Wikinews | documents | CC BY 4.0 after 2024-12-16, CC BY 2.5 from 2005-09-25, public domain before (`Wikinews:Copyright`, read 2026-12-08) | dump of 2026-12-01 |
| `Qwen/Qwen3-8B` | generator of the first build | Apache-2.0 on the model card | `b968826` |

Planned for training and never used, because training did not start: SNLI (CC BY-SA 4.0), MultiNLI (mostly OANC) and the `cross-encoder/nli-deberta-v3-small` and `-xsmall` checkpoints (Apache-2.0), all as in ADR 0019.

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
- `train.py`: fine-tuning and INT8 export. It has never been run.
- `kaggle_push.py`: writes a private GPU kernel folder for `kaggle kernels push`.
- `benchmarks/aggrefact/finetuned.py`: the dev comparison of the keep rule. It reproduces the stage 5 and 6 figures of the shipped default and has not compared a new model.

Generated text is not committed.
