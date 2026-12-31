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

Status, 2026-12-20: B2 has run at small, base and ModernBERT-base size ([results](../results/btm-b2-runs.md)); B2's large arms have not run. B3 passed P-B3 with 18,796 items ([results](../results/btm-b3-data.md)). B4's `deberta-v3-large` teacher finished all 23,590 steps over four Kaggle runs, the last being `lumen-btm-b4-teacher-r4`, and its INT8 and FP32 exports are kept there; it has not been scored. All six noise-tolerance runs have finished, none scored ([status](../results/btm-b2-runs.md#b4-teacher-and-noise-seeds)). The sections above describe the earlier stage 8 plan and its status on 2026-12-08.

Every job names the step it must start from: `RESUME` in `train_b2.py` for the paused runs, step 0 for all others, in every job group. The run stops before any training unless exactly one saved state at that step is attached, and a job that starts at step 0 stops if a state exists, so no group resumes or restarts a run silently. Each loaded state's SHA-256 and the plan hash (data, batches, rate) are printed. The state holds the model, optimiser, schedule, gradient scaler and, since 2026-12-20, the random state; it is saved every 30 minutes, at the time limit and on SIGTERM, and deleted only after every output file has been read back and matches its hash. States saved before 2026-12-20 hold no random state, so dropout after such a resume differs from an uninterrupted run. `python/tests/test_btm_resume.py` checks on CPU, with a tiny model, that a paused and resumed run ends with the same weights and plan hash as an uninterrupted one, and that a missing, duplicated or wrong-step state stops the run. `python/tests/test_btm_run.py` checks that a killed process or worker fails the run by name; the `btm-resume` workflow runs both.

Training and export are separate processes. Training ends by writing the FP32 weights (`fp32/`, with `record.json`) and the tokenizer to the kernel's output, before the ONNX export starts; `train.json` is written last and marks a finished run. A failed job leaves `<name>.failed` with the reason and what was kept, and the kernel exits with an error. Kaggle keeps the output of a failed kernel for download (`kaggle kernels output`; `kaggle kernels files` lists nothing), but refuses that kernel as an input of another one (both checked 2026-12-20). So if only the export failed, download `<name>/`, upload it as a private Kaggle dataset, attach that with `push.py --dataset` and run the same group again: the export starts from the kept weights, without training. The CPU test covers the export from kept weights; the dataset route itself has not been used yet. A finished run, the teacher or a noise seed, stops the run when its output is not attached, instead of training again.

| script | does |
| --- | --- |
| `generate.py`, `documents.py` | B3 documents and items |
| `long_documents.py`, `generate_documents.py`, `clean_documents.py` | whole-passage items: documents, items, overlap checks ([rules](../../docs/prereg/2026-12-31-document-items.md)) |
| `train_documents.py` | T1, the large and base checkers on those items ([rules](../../docs/prereg/2026-12-31-document-training.md)) |
| `prompted_dev.py`, `../aggrefact/prompted_eval.py` | a prompted Gemma-4-E4B on dev and its verdict ([rules](../../docs/prereg/2026-12-31-prompted-gemma.md)) |
| `build_llama.py` | compiles the model server once on a CPU machine, so GPU runs can reuse it |
| `train_gemma.py` | tunes Gemma-4-E4B on the document items, with a trial mode ([rules](../../docs/prereg/2026-12-31-tuned-gemma.md)) |
| `agreement.py` | measures how far the untuned Gemma already agrees with the document items, before GPU hours go into tuning it |
| `overlap.py` | drops items too close to the safety floor; `train_b2.py` needs it inlined |
| `label.py` | blind label sheets, redesign filter, P-B3 verdict |
| `teacher.py` | Decido-1 labels for arm T |
| `train_b2.py`, `student.py` | B2 and B4 teacher training, INT8 export |
| `push.py` | writes a Kaggle kernel folder from a script |
| `../portable/` | the layer `student.py` uses to find its service, checkpoint and share a run; a kernel needs its modules inlined, in the order of [its README](../portable/README.md) |
| `fetch_checkpoint.py` | reads a private checkpoint from the one kernel that holds it, for the `aggrefact` workflow; refuses a run without `train.json` and its parity or with a `state.pt`, checks the files against the recorded hashes and, for the teacher, against hashes pinned in the script; `--fp32` adds the FP32 weights |
| `score_b2.py`, `floors.py`, `parity.py` | dev-B scores, floor checks, parity |

`train_b2.py` queues the label-flip runs first. A Kaggle batch job that is cut off is treated as saving nothing, so a job is pushed only when its estimate leaves a fifth of the weekly quota unused, and split otherwise.
