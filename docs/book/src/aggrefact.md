# LLM-AggreFact head-to-head

Lumen's sentence checker against three open grounding checkers on [LLM-AggreFact](https://huggingface.co/datasets/lytang/LLM-AggreFact), a public benchmark of claims labelled by people. **Lumen is the least accurate of the four on all eleven subsets, and the fastest.**

Source of every number measured here: `benchmarks/results/aggrefact-2026-12-07.md`. Per-claim records without any dataset text: `benchmarks/results/aggrefact-2026-12-07-shards/`. Label type: measured against the benchmark's human labels.

## Balanced accuracy

![Balanced accuracy per subset](aggrefact-bacc.svg)

| Checker | Average of 11 subsets, percent |
| --- | ---: |
| MiniCheck-Flan-T5-Large | 74.4 |
| MiniCheck-RoBERTa-Large | 73.2 |
| Vectara HHEM-2.1-Open | 71.9 |
| Lumen verifier (`lumen-verify` 0.1.2, `nli-deberta-v3-xsmall`) | 63.2 |

- Lumen trails the best checker on a subset by 7.2 to 20.1 points. The smallest gaps to any checker are 4.0 points (HHEM on Reveal) and 4.2 (HHEM on RAGTruth, whose interval includes zero). The largest is 20.1 (MiniCheck-Flan-T5-L on AggreFact-XSum).
- The failure is one-sided. Lumen rejects between 88.0% and 99.3% of unsupported claims, and keeps only 9.1% to 68.7% of supported ones. It is a strict checker that calls much true text unsupported.

## Speed

![Latency per claim](aggrefact-latency.svg)

| Checker | p50, seconds per claim | p95 | mean |
| --- | ---: | ---: | ---: |
| Lumen verifier | 0.22 | 1.32 | 0.35 |
| HHEM-2.1-Open | 0.73 | 6.78 | 1.97 |
| MiniCheck-RoBERTa-L | 2.50 | 9.51 | 3.18 |
| MiniCheck-Flan-T5-L | 2.76 | 18.29 | 5.87 |

Much of the speed comes from reading less. For each claim Lumen scores the three document sentences that share the most words with it, plus at most two short windows; the other checkers read the whole document. Compare the speeds with the accuracy above in mind.

## Larger models, published, not rerun

Averages shown on the [LLM-AggreFact leaderboard](https://llm-aggrefact.github.io), read on 2026-12-07. Lumen did not run these.

| Model | Published average, percent |
| --- | ---: |
| Bespoke-MiniCheck-7B | 77.4 |
| Granite Guardian 3.3 8B | 76.5 |
| MiniCheck-Flan-T5-L | 75.0 |

The last row is a check on the harness: our run of the same model averages 74.4. The leaderboard showed no Lynx row, so no Lynx figure is given.

## How it was run

- The test split at revision `981dfd0bd8e58e7238a9ab92b2e6ea44bce918e4`, up to 1,000 claims per subset drawn with seed 0. Every checker scored the same claims. Intervals are 95% bootstrap.
- Each checker as published: Lumen at its default thresholds (a claim passes only when every sentence is `supported`), the others at 0.5. Nothing was fitted on this data.
- GitHub-hosted 4-CPU runners, one claim at a time, in runs 47796055456 and 47850252289. CPU models differ between runners. Eight subsets ran the four checkers in one process. ClaimVerify, ExpertQA and Wice lost their runners that way and were run with one checker per job, so latency is not from one machine.
- In those three subsets each process was capped at 13 GB. HHEM failed on 54 claims and MiniCheck-Flan-T5-L on 9; a failure counts as unsupported, and leaving them out moves no figure by more than 0.5 points. Peak memory there was about 1.2 GB for Lumen, 2.6 GB for MiniCheck-RoBERTa-L, and 13 GB for HHEM and MiniCheck-Flan-T5-L.
- `lumen-verify` 0.1.2 predates the M54 speed change on `main`.
- Run it again with the `aggrefact` workflow. It needs a Hugging Face token for an account that accepted the dataset's terms.

## Licences

| Item | Licence |
| --- | --- |
| LLM-AggreFact (only scores and aggregates are committed) | CC BY-ND 4.0 |
| HHEM-2.1-Open, and its `google/flan-t5-base` tokenizer | Apache-2.0 |
| MiniCheck weights; MiniCheck code | MIT; Apache-2.0 |
| `cross-encoder/nli-deberta-v3-xsmall`, from which Lumen's ONNX export comes; Lumen | Apache-2.0 |
