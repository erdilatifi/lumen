# Grounding stage 8: fine-tuned verifiers on LLM-AggreFact dev

Run 49182241676, 9585 claims scored by every system, base `probe@claude/ship-combiner-2side-a02429`. The test split was not read. Rule: `docs/prereg/2026-12-08-grounding-s8-finetune.md`.

| system | AUROC | BAcc, held-out cut | AUROC combined | BAcc combined | BAcc product | decided (dev-B) |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| `shipped` | 0.7383 | 68.83 | 0.7790 | 70.33 | 66.88 | 5.0% at 97.4 |
| `lumen-ground-small` | 0.7389 | 68.83 | 0.7767 | 69.55 | 68.66 | 3.7% at 97.2 |
| `lumen-ground-xsmall` | 0.7459 | 68.51 | 0.7843 | 70.28 | 68.48 | 2.8% at 99.1 |

## `lumen-ground-small` against the base

- Score alone: AUROC +0.0006 [-0.0093, +0.0106], BAcc -0.00 [-1.12, +1.11].
- Rule line 1 score alone: FAIL.
- Rule line 2 with the combiner: FAIL.
- Rule line 3 product verdict: pass.
- Rule line 4 decided claims: FAIL.

## `lumen-ground-xsmall` against the base

- Score alone: AUROC +0.0076 [+0.0004, +0.0144], BAcc -0.32 [-1.24, +0.58].
- Rule line 1 score alone: FAIL.
- Rule line 2 with the combiner: FAIL.
- Rule line 3 product verdict: pass.
- Rule line 4 decided claims: FAIL.

## By subset: AUROC

| subset | shipped | lumen-ground-small | lumen-ground-xsmall |
| --- | ---: | ---: | ---: |
| AggreFact-CNN | 0.612 | 0.609 | 0.652 |
| AggreFact-XSum | 0.692 | 0.696 | 0.714 |
| ClaimVerify | 0.823 | 0.817 | 0.817 |
| ExpertQA | 0.546 | 0.540 | 0.562 |
| FactCheck-GPT | 0.803 | 0.795 | 0.793 |
| Lfqa | 0.871 | 0.873 | 0.867 |
| RAGTruth | 0.718 | 0.751 | 0.738 |
| Reveal | 0.914 | 0.900 | 0.906 |
| TofuEval-MediaS | 0.670 | 0.667 | 0.664 |
| TofuEval-MeetB | 0.726 | 0.735 | 0.726 |
| Wice | 0.748 | 0.745 | 0.767 |

## Verdict

**Neither model is kept.** The shipped verifier is unchanged, so no combiner or two-sided threshold was refitted. Stage 8 is closed: the variant's pre-registration allows no further one.

| rule line | shipped | ground-small | ground-xsmall |
| --- | --- | --- | --- |
| 1 score alone (needs AUROC +0.03, BAcc +2) | base | FAIL | FAIL |
| 2 with the stage 5 combiner (same bars) | base | FAIL | FAIL |
| 3 product verdict, average BAcc | 66.88 | pass, 68.66 | pass, 68.48 |
| 4 decided claims on dev-B at 95% | 5.0% at 97.4 | FAIL, 3.7% at 97.2 | FAIL, 2.8% at 99.1 |
| 5 swaps, at least 101 of 106 | 101 | pass, 101 | FAIL, 100 |
| 6 human labels, at least 94 of 100, kappa 0.60 | 94, 0.87 | FAIL, 92, 0.83 | FAIL, 92, 0.83 |
| 7 p50 per claim, at most 2.5 times shipped | 128.1 ms | pass, 164.7 ms | pass, 127.2 ms |
| 8 INT8 file and peak memory (200 MB, 1 GB) | 264 MB peak | pass, 172.5 MB, 345 MB | pass, 87.4 MB, 265 MB |

The higher product BAcc of both models comes from their low cuts: with the cut chosen on the other ten subsets for every system, the gain is 0.00 (small) and -0.32 (xsmall).

## Decided coverage by side at 95% precision, dev-B (3835 claims)

| system | supported | unsupported | overall |
| --- | --- | --- | --- |
| shipped | 5.0% (191 claims) at 97.4 [94.0, 99.1] | 0% | 5.0% |
| ground-small | 3.7% (142 claims) at 97.2 [92.9, 99.2] | 0% | 3.7% |
| ground-xsmall | 2.8% (107 claims) at 99.1 [94.9, 100.0] | 0% | 2.8% |

## Label check before training

Filters fitted on the pilot (`t_nli` 0.0326, `t_sim` 0.6703) dropped 1735 of 5618 deletion negatives, leaving 5804 positives, 3883 deletion negatives and 1392 number swaps. Of 200 items drawn with seed 2, a separate model session that saw only passage and claim disagreed with the intended label on 2, both deletion negatives; a second one agreed with the first on both. 2 wrong of 200 passes the limit of 4. This is a model check, not a human check, and the positives are built from sentences of their passage, so they are the easy side of it.

## Training

`train.py` on a Kaggle T4: 119,892 pairs (SNLI 30,000, MultiNLI 60,000, 9,964 generated items three times), supported share 0.381, 2 epochs, 1,115 generated items held out. Frozen `supported` cuts 0.07 (small) and 0.11 (xsmall). Base revisions `fa28048` and `a150876`; INT8 SHA-256 `c6f7d3e60816e6656c2aba0c2c5db1f61e4c718fcfbd928b33c67106e312351a` (small) and `c3135f480b8713533718f1d8d0fcdf77e4cef0fc3561f04e6db652cfd1686d85` (xsmall). The models are not published.

## Reproduce

Rule lines 1 to 4: `python benchmarks/aggrefact/finetuned.py` on the shards beside this file, base `probe@claude/ship-combiner-2side-a02429`. Lines 5 to 8: `lumen lab verify-bench <claims file> --verifiers <backend>` on `benchmarks/labels/claims-swaps.jsonl`, `claims-human-adjudicated.jsonl` and `claims-construction.jsonl` with the exported model under `<models dir>/backends/`; latency is the p50 over those 306 claims on one Windows 11 laptop in one session, memory the peak working set of that process.
