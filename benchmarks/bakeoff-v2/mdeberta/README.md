# mdeberta-v3-base-xnli on the bake-off v2 sample

Reported only, as section 6 of `docs/prereg/2026-11-23-better-signals.md` registers it. Scored in M48 (O28) by the `backend-exports` job of `.github/workflows/machine-checks.yml`, run 47701933089 on a GitHub `ubuntu-latest` runner (https://github.com/erdilatifi/lumen/actions/runs/47701933089).

- Sample: a logged fit read (milestone M48, output sha256 `c3517433…34af`, the same as M34's) rebuilt `sample.json` exactly: 198 answers, 33 groups, sha256 `c459a6db…3608`. The 20-answer probe projected well under the time budget, so the whole sample ran.
- `report.json`: `lumen-lab bakeoff-report` with mdeberta as its own base and no eligible backend, so its "gain vs base" fields are empty and its default-rule line names no change. xsmall was not rerun, so the comparison with xsmall (0.720 [0.679, 0.768]) is unpaired.
- Sentence AUROC 0.719 [0.670, 0.774], AURC 0.032 [0.018, 0.050], guarded AUROC 0.721 [0.671, 0.776]; 8 sentences missing, as for every backend. Typed guards fire on 6 of 1,163 human-supported sentences (0.52% [0.24, 1.12]). Label type: human-labelled (RAGTruth annotators), fit split, registered sample.
- `timing.json`: p50 6,645.9 ms, p95 13,915.0 ms, 0.9 sentences/s, peak 1.21 GB (maximum resident set size), 339 MB int8 on disk. Measured on the runner, so not comparable with the laptop timings in `../report.md`.
- `fired.jsonl`: the guard fires on this sample.

mdeberta is multilingual and the language gate is unchanged; nothing in the configuration changes.
