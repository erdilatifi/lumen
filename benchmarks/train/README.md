# Clean multi-hop training data (grounding stage 8)

Status, 2026-12-08: **not generated, no model trained.** The plan's generator needs a GPU. The development machine has none (5.8 GB RAM, no local LLM), free GitHub runners have none, and no Kaggle credential is available to the project.

## Sources and licences

| source | use | licence | checked |
| --- | --- | --- | --- |
| Rust Book, Rust Reference | documents | MIT or Apache-2.0 | ADR 0019 |
| rmcp | documents | Apache-2.0 code, CC-BY-4.0 docs | ADR 0019 |
| SNLI, MultiNLI | base training data | CC BY-SA 4.0; mostly OANC | ADR 0019 |
| `Qwen/Qwen3-4B`, `Qwen/Qwen3-8B` | generator | Apache-2.0 on the model card | 2026-12-08 |

Excluded: ANLI, WiCE, tasksource, FactCG, MiniCheck and Bespoke data, and anything drawn from the sources of the 11 AggreFact subsets. Wikipedia is left out until it is checked against those sources.

## What exists

`negatives.py` holds the two negative constructions, which need no model: deleting the sentences that carry one edge of a chain (dropped if a remaining sentence still covers 60% of the deleted words), and swapping a number for one the document does not state.

## Rules fixed before any generation

- Data: hand-check 200 items. Use the recipe only if the one-sided 95% Clopper-Pearson upper bound of the label error is below 3% (at most 1 wrong in 200).
- Model: keep only if AggreFact dev AUROC gains at least 0.03 and balanced accuracy at least 2 points over the best configuration of stages 0 to 6 (0.778 and 70.0, harness combiner), and Cohen's kappa on `claims-human-adjudicated.jsonl` does not fall below 0.60.
- Training: `cross-encoder/nli-deberta-v3-small` and `-xsmall`, binary head, 512 tokens; INT8 ONNX export with a parity check; an ADR in the form of ADR 0019.
