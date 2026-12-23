# LLM-AggreFact result

Lumen's sentence checker on [LLM-AggreFact](https://huggingface.co/datasets/lytang/LLM-AggreFact), a public benchmark of claims labelled by people. **The checker still makes many mistakes: it averages 65.4% balanced accuracy over the eleven subsets.** M57 raised the average from 63.2; at the margin first chosen on this benchmark alone it reached 67.1, but on RAGTruth 7.4% of the answers it released as supported held a labelled hallucination, so the shipped margin caps that risk at 5% (below). The build has since gained a set-cover premise and a margin of 0.36; the test figures on this page are for M57 at 0.35, and the current build has been scored on the dev split only (`benchmarks/results/r1b-risk-cap.md`).

Source of every number measured here: `benchmarks/results/aggrefact-2026-12-08-m57-capped.md`, which pairs the shipped M57 run (47998353616) with the run at margin 0.05 (47912281515) and the earlier builds. Per-claim records without any dataset text: `benchmarks/results/aggrefact-2026-12-08-m57-capped-shards/`. The M57 changes were chosen on the dev split: `benchmarks/results/aggrefact-2026-12-07-ablation.md`. Label type: measured against the benchmark's human labels.

## Balanced accuracy

| Build | Average of 11 subsets, percent |
| --- | ---: |
| Lumen verifier (M57, `nli-deberta-v3-xsmall`, margin 0.35) | 65.4 |
| Lumen verifier, M57 at margin 0.05 | 67.1 |
| Lumen verifier before M57 (`lumen-verify` 0.1.2) | 63.2 |

- The margin cap costs 1.7 points against margin 0.05 (67.1), most on Wice (3.9), FactCheck-GPT (3.1) and AggreFact-CNN (2.9). On the RAGTruth QA fit split, the share of answers released with a `supported` sentence that contain a labelled hallucination falls from 7.4% to 4.8% [3.4, 6.4] (`benchmarks/results/m57-margin-fit.md`).
- The failure is one-sided. Lumen rejects between 85.3% and 98.5% of unsupported claims, and keeps only 13.3% to 78.3% of supported ones.
- Most of the gain is the threshold, not the ranking: AUROC averages 0.739, against 0.735 before. With `assurance: "high"`, which sends uncertain sentences to `nli-deberta-v3-small`, the average is 67.2 at 0.36 s p50 (`benchmarks/results/aggrefact-test-m57-capped-run.md`).

## Speed

| Build | p50, seconds per claim | p95 | mean |
| --- | ---: | ---: | ---: |
| Lumen verifier | 0.19 | 1.70 | 0.44 |
| Lumen verifier, M57 at margin 0.05 | 0.16 | 1.54 | 0.40 |
| Lumen verifier before M57 (0.1.2) | 0.22 | 1.32 | 0.35 |

Much of the speed comes from reading less. For each claim Lumen scores the three document sentences that share the most words with it, then at most two short windows, and only when none of those settles the claim and no sentence shares three quarters of the claim's words, the two best of up to sixteen overlapping 1,500-character chunks of the whole document. On the same runners `main` before M57 took 0.11 s at p50 and 0.38 s at p95; the chunks cost most of the difference. Read the speed with the accuracy above in mind.

## How it was run

- The test split at revision `981dfd0bd8e58e7238a9ab92b2e6ea44bce918e4`, up to 1,000 claims per subset drawn with seed 0. Intervals are 95% bootstrap.
- Lumen at its default thresholds (a claim passes only when every sentence is `supported`). Nothing was fitted on the test split; the M57 margin and reading rules were chosen on the dev split.
- GitHub-hosted 4-CPU runners, one claim at a time, in runs 47796055456, 47850252289 and 47912281515. CPU models differ between runners, so latency is not from one machine. In ClaimVerify, ExpertQA and Wice, run in separate jobs, peak memory was about 1.2 GB.
- `lumen-verify` 0.1.2 predates the M54 speed change on `main`. Every test read is logged in `benchmarks/aggrefact/reads.jsonl`; run 47903949525, of code later changed, finished but was never read.
- Run it again with the `aggrefact` workflow. It needs a Hugging Face token for an account that accepted the dataset's terms.

## Licences

| Item | Licence |
| --- | --- |
| LLM-AggreFact (only scores and aggregates are committed) | CC BY-ND 4.0 |
| `cross-encoder/nli-deberta-v3-xsmall`, from which Lumen's ONNX export comes; Lumen | Apache-2.0 |

## Deciding only when confident

A checker can also leave a claim undecided when its score is not decisive, and be judged on the claims it does decide. `benchmarks/aggrefact/selective.py` fits one pair of cut-offs on the dev split: a claim is called supported above the upper one and unsupported below the lower one, and a side is used only if the one-sided 95% lower bound of its accuracy on dev is at least 95%. The cut-offs were then applied once to the test records of the M57 run (`benchmarks/results/aggrefact-2026-12-08-selective-test.md`, logged in `benchmarks/aggrefact/reads.jsonl`).

| Checker | Supported at score | Unsupported at score | Claims decided, test | Correct among decided |
| --- | ---: | ---: | ---: | ---: |
| Lumen verifier (M57, `nli-deberta-v3-xsmall`) | 0.9914 | never | 7.8% [7.3, 8.3] | 96.3% [94.7, 97.6] |

- With the shipped model only the supported side qualifies: on dev no score is low enough that 95% of the claims below it are unsupported, because the model also gives near-zero scores to many supported claims it cannot match to one passage. The other 92.2% of claims are left undecided.
- Coverage is uneven: 16.2% of ClaimVerify and 15.7% of Lfqa are decided, 0.9% of AggreFact-XSum. Accuracy among decided claims ranges from 81.2% (FactCheck-GPT, 16 claims) to 100%.
- Larger NLI models decide fewer claims on dev, not more: `nli-deberta-v3-base` 4.0% and `-large` 3.7% (`benchmarks/results/aggrefact-2026-12-08-selective-dev.md`), because their scores crowd near 1 and the cut-off has to rise. A useful abstaining checker needs a model whose low scores mean "unsupported" as reliably as its high scores mean "supported".
- This is not 95% accuracy on the benchmark; the headline figure above stays the average balanced accuracy over every claim.
