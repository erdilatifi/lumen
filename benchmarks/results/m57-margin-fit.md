# NLI margin on the RAGTruth QA fit split (M57)

One logged read of the fit split (run 47967115989, `benchmarks/reference/ragtruth-qa.reads.jsonl`), scored by M57 code with `nli-deberta-v3-xsmall` built at each margin (run 47988716105; 0.05 from run 47920762498). Label type: external human-labelled (RAGTruth annotators). Risk is the share of answers released with a `supported` sentence that contain a labelled hallucination; intervals are 95% cluster-bootstrap over question groups. AggreFact dev balanced accuracy is replayed from one build at 0.45 (run 47966879601, `aggrefact-2026-12-08-margin-dev.md`).

| Margin | Coverage | Risk | Primary released / errors | AggreFact dev BAcc |
| ---: | ---: | ---: | ---: | ---: |
| 0.45 | 0.736 [0.706, 0.768] | 0.028 [0.017, 0.040] | 187 / 2 | 61.5 |
| 0.35 | 0.806 [0.779, 0.834] | 0.048 [0.034, 0.064] | 211 / 5 | 63.9 |
| 0.25 | 0.833 [0.806, 0.858] | 0.056 [0.041, 0.071] | 218 / 8 | 64.9 |
| 0.15 | 0.855 [0.831, 0.880] | 0.064 [0.048, 0.080] | 224 / 9 | 65.3 |
| 0.10 | 0.864 [0.840, 0.887] | 0.068 [0.052, 0.084] | 225 / 9 | 65.6 |
| 0.05 | 0.875 [0.853, 0.897] | 0.074 [0.057, 0.092] | 228 / 10 | 65.8 |

Sentence AUROC 0.758 and answer AUROC 0.686 at every margin: the margin moves the line, not the ranking. Times differ by runner and are not compared here. Per-margin reports: `m57-margin-fit/`.
