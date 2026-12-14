# Beat-the-market, checks before batch 3

The tools that stages B5 to B7 measure with, checked on the shipped model (`nli-deberta-v3-xsmall`, sha `3fac2500c45c`, margin 0.35). Dev and fit splits only. Ledger rows 84 to 96.

## Verdict

| Harness | Can batch 3 trust it? |
| --- | --- |
| `ragtruth_risk.py` | Yes. It reproduces the recorded M57 release risk exactly. |
| `premises.py` | For ranking variants only. It is close to the product on average, not claim for claim. |
| `premises.py` on 4-core runners | Yes, the workflow step runs. P-B5 latency counts from there. |
| `cascade_band.py` | Yes for routing, after a fix: it now routes each sentence, as the product does. Fit it on tier shards, and take keep figures from the product's `:high` run. |
| `calibrate_tier.py` margin replay | For choosing a margin to try. It can read higher than the product. |
| `calibrate_tier.py` combiner refit | Yes. It runs on the shipped model's dev shards and its product column matches. |

**Rule for B5.** Python harness numbers only rank variants. Every keep decision and every reported figure comes from the product itself (`lumen@<ref>+<backend>`) on the same shards.

**Rule for B7.** A margin picked from the replay grid is confirmed by a product run built at that margin, with its RAGTruth risk measured there, before it is kept.

## RAGTruth fit release risk

**`main` is over the 5% cap.** M57 reproduces at 0.0484; the set-cover premise (PR #33, merge `bb1e35e`) takes it to 0.0511. This branch does not change the product.

All runs use the same 1,590 fit requests of the logged read (records sha `c3517433065c`), with `ragtruth_risk.py measure --product`.

| Build | Risk | Errors / released | Coverage | 95% interval | File |
| --- | ---: | ---: | ---: | --- | --- |
| `ab25b74`, M57 | 0.0484 | 62 / 1282 | 0.8063 | 0.0339 to 0.0638 | `btm-b3-ragtruth-risk-m57.md` |
| `2629cdd`, last `main` before PR #33 | 0.0484 | 62 / 1282 | 0.8063 | 0.0339 to 0.0638 | `btm-b3-ragtruth-risk-2629cdd.md` |
| `bb1e35e`, PR #33 merged | 0.0511 | 66 / 1292 | 0.8126 | 0.0365 to 0.0669 | `btm-b3-ragtruth-risk-bb1e35e.md` |
| `068d867`, `main` | 0.0511 | 66 / 1292 | 0.8126 | 0.0365 to 0.0669 | `btm-b3-ragtruth-risk-product.md` |

- From M57 to `2629cdd`, and from `bb1e35e` to `main`, no sentence gains or loses a `supported` verdict.
- PR #33 moves 183 sentences into `supported` (6 of them hallucinated) and 11 out (1 hallucinated). Its set-cover premise (`5f16610`) raises scores past the line.
- Released answers go from 1282 to 1292 and errors from 62 to 66: 13 answers newly released (2 with an error), 3 newly carrying an error, 3 removed (1 with an error).
- No release tag contains `5f16610`, so published versions do not carry it. The next release would.
- The guarded Python `closest3-gated` reads 0.0492 (63 / 1280, coverage 0.8050, 0.0348 to 0.0643) on the same requests, under the cap the product exceeds; without the guards it reads 0.0589 (78 / 1325). A Python risk figure cannot stand in for the product's (`btm-b3-ragtruth-risk-variant.md`).
- `2629cdd` and `bb1e35e` were run on the 422 answers whose sentences differ between M57 and `main` in span, verdict, score or reasons. The other 1,168 reports are taken from the `main` run.

## Premise parity

`closest3-gated` in Python against `lumen@claude/ship-combiner-2side-a02429+nli-deberta-v3-xsmall`, 9,585 dev claims, the same shards.

| Python side | Balanced accuracy, Python / product | Difference (95%) | dev-B difference | Claim decisions that differ | File |
| --- | --- | --- | --- | ---: | --- |
| without the product's guards | 68.15 / 66.85 | 1.30 (0.70 to 1.84) | 1.87 | 393 | `btm-b3-premise-parity-noguards.md` |
| with the guards (default) | 66.99 / 66.85 | 0.14 (-0.03 to 0.33) | 0.05 (-0.26 to 0.39) | 73 | `btm-b3-premise-parity.md` |

What was fixed to get there:

- The product's sentence and claim splits come from the `splits` example. No claim is split differently.
- The two long chunks the product keeps now stay candidates for the question and clause steps. Python dropped their text before, and stopped with an error on requests that carry a question.
- The question step and the clause step are ported.
- The contradiction, word-swap, negation and typed guards are the product's own functions, run through the `splits` example on the premises the variant read. They are on by default; `--no-guards` switches them off.

What still differs, with the guards on: 73 claim decisions, 72 of them from a score and 1 from a verdict, and 2,692 of 10,408 sentence scores by more than 0.005 (higher on 1,478, lower on 1,214).

- Scores. The same premise and claim, with the same model and tokenizer files on one machine, give 0.4008 in the product and 0.473 in Python (0.4615 with graph optimisation at basic or off). The product links ONNX Runtime 1.31.0; the local Python had 1.32.0. The dev runs used 1.31.0 in Python and still differ, so the runtime version alone is not shown to be the cause.
- The guards see the Python scores, so where a score differs the premise they read can differ too.

## B7 margin replay

The grid scores shards built at margin 0.45 and replays each lower margin from the stored verdicts. The margin also decides how much the product reads: the whole chunk and the set cover are tried only when no first premise scores `supported` plus the margin. So a higher build margin can reach higher scores than a product built at the lower one.

Checked on the first 300 logged fit requests (2,332 sentences), shipped model, product build of `main`:

| Replay | Against a product run at | `supported` differs | Scores differ by more than 0.005 |
| --- | --- | ---: | ---: |
| 0.45 to 0.35 | 0.35 (the recorded `main` reports) | 0 | 52 |
| 0.45 to 0.05 | 0.05 | 3, all `supported` in the replay only | 125 |

## B7 combiner refit

Leave one subset out over 9,585 dev claims: balanced accuracy 66.85 to 67.07, gain 0.22 (needs 0.50), worst subset -1.25. No weights are committed. Swap, human and RAGTruth floors were not measured, since the gain already stops it (`btm-b3-combiner-refit.md`).

## B8 cascade parity

`cascade_band.py` routed whole claims on the claim score. The product routes each sentence on its fast score (`low <= score < high`), so the harness does the same now, and fitted band bounds are rounded to the 4 decimals the product holds. `ragtruth_risk.py`'s cascade scorer routes the same way.

Checked on 3,300 AggreFact dev claims (300 per subset, 3,806 sentences, 554 routed), band 0.3 to 0.9, both margins 0.35: the merge of the fast and accurate shards against the product's `:high` run (`main` at `068d867`, run 49383656093).

| Subsets | Sentences (routed) | Scores differ by more than 0.005 | Verdicts differ |
| --- | ---: | ---: | ---: |
| ExpertQA, FactCheck-GPT, RAGTruth, TofuEval-MeetB | 1,251 (205) | 0 | 0 |
| all 11 | 3,806 (554) | 270 | 27 |

Over all 3,300 claims, 8 claim decisions differ and balanced accuracy is 67.28 for the merge against 67.07 for the product.

The differences are not from routing. Each system and subset is a separate runner job, and scores differ between jobs for the same input: on sentences no tier swap touches, the `:high` run and the fast run disagree in CNN, ClaimVerify, Lfqa, MediaS and Wice, and match in the other six. The INT8 model does not give bit-identical scores on every runner.

**Rule for B8.** Fit the band with `cascade_band.py`. The keep decision, the escalated share, latency and every reported figure come from the product's `:high` run on the same claims. `cascade_band.py`'s latency counts the whole claim twice when any sentence escalates, so it reads higher than the product.

## 4-core runner step

`aggrefact.yml` takes a `premises` input: it builds the `splits` example, then scores the variants on `ubuntu-latest` (it stops below 4 cores) with ONNX Runtime 1.31.0. Dev split only.

## Seen along the way

- Scores for the same input differ between GitHub runner jobs (table under B8), which can move a comparison of shards from separate jobs by about 0.2 points of balanced accuracy.
- The P-B5 keep rule compares against `closest3`, which is ungated, while `main` ships the gated selection. The pre-registration is left as it is.

## Reads

Dev reads are in `benchmarks/aggrefact/reads.jsonl`. The fit runs use the export of the logged read; no new export was made and no test split was read.

## Reproducing

```
python benchmarks/aggrefact/ragtruth_risk.py measure --records fit.jsonl --reports <reports of a build over fit.requests.jsonl> --product --out <name>
gh workflow run aggrefact.yml --ref <branch> -f split=dev -f premises=nli-deberta-v3-xsmall
gh workflow run aggrefact.yml --ref <branch> -f split=dev -f max_per_subset=300 -f chunks=1 -f systems='["lumen@<sha>","lumen@<sha>+nli-deberta-v3-small","lumen@<sha>:high"]'
python benchmarks/aggrefact/premises.py parity --shards <premises shards> --product <product shards> --system <lumen@ name> --variant closest3-gated --margin 0.35 --out <name>
```

The product shards are those of run 49177623856.

The one-premise score difference: RAGTruth fit record 11865, claim `(Passage 3)`, premise bytes 82 to 191 of its first passage. `lumen verify` on a request with that claim as the answer and that premise as the only passage gives the product's number; `premises.Backend` on the same pair gives Python's.
