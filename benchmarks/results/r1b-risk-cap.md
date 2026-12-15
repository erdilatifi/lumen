# Bringing the release risk back under the cap

Label types: measured (floors, dev scores, replay); human-labelled by the RAGTruth annotators (release risk). Rule and candidates: `docs/prereg/2026-12-14-release-risk-cap.md`.

`main` with the set-cover premise read 0.0511 RAGTruth fit release risk against a cap of 0.05. The shipped repair keeps set-cover and raises the NLI `uncertain` margin from 0.35 to 0.36.

## Candidates

| Candidate | Change | Dev balanced accuracy | Fit release risk | Risk source | Swaps, runner | Human, runner |
| --- | --- | ---: | ---: | --- | ---: | ---: |
| `main` | none, margin 0.35 | 66.8 | 0.0511 (66 of 1292) | product | 101 of 106 | 94 of 100 |
| m036, shipped | margin 0.36 | 66.8 | 0.0490 (63 of 1285) | product | 101 of 106 | 94 of 100 |
| b1 | cover bar 0.46 | 65.9 | 0.0499 (64 of 1283) | replay | 101 of 106 | 94 of 100 |
| b2 | cover only for unsupported claims | 65.8 | 0.0497 (64 of 1288) | replay | 101 of 106 | 94 of 100 |
| c | set-cover removed | 63.9 | 0.0484 (62 of 1282) | product, M57 build | 101 of 106 | 94 of 100 |
| m045, reported only | margin 0.45 | 64.7 | 0.0310 (37 of 1194) | product | not read | not read |

Coverage at margin 0.36 is 0.8082, against 0.8126 on `main`. The 95% cluster bootstrap of its risk is 0.0351 to 0.0637, so the upper bound is above the 0.05 cap: it passes on the point estimate the preregistration uses, not with room to spare. The fit split was used to choose the repair, so 0.0490 is a fitted figure and not an estimate on unseen data.

- Dev scores: `aggrefact-2026-12-15-r1b-risk-cap-dev.md`, run 49448043603, 1000 claims per subset, seed 0. No test split was read.
- Product risk: `r1b-release-risk-m036.md` and `r1b-release-risk-m045.md`, over the 1,590 requests of the logged fit export (records sha `c3517433065c`). No new read was made.
- Margins 0.36 to 0.45 replayed from the 0.45 build: 0.0490, 0.0492, 0.0464, 0.0450, 0.0406, 0.0385, 0.0372, 0.0336, 0.0323, 0.0310. The smallest value at or under the cap, 0.36, went forward.

## Floors and where they are read

The 101 of 106 swaps bar is read by `verify-speed` (`aggrefact-2026-12-08-stage2-gated.md`: "The 101 of 106 bar is checked again by verify-speed after any Rust port"). Run 49468958628 read `main` and the four selectable candidates in one job on one Linux runner (Intel Xeon Platinum 8573C) with `benchmarks/verify-speed/speed.py`.

A first local read used another method and is a diagnostic only. It ran batch `lumen verify`, which splits an answer into sentences, and counted a claim as `supported` only when every sentence was. Swap w008 (`Parse a small number of HTTP requests. 4.`) splits in two there, so m036, b1, b2 and the revert read 100 of 106 and m045 read 101. `verify-speed` scores the claim whole. The other five misses are the same in both reads; w018 is `supported` in both (0.898 local batch, 0.883 runner).

The runner read was made after the local figures were seen. The rule, the bars and the candidates are unchanged.

## Limits

- The fit risk was measured on one Windows machine, because the records cannot leave it. Scores differ by small amounts between machines (ledger rows 93 and 96), and the figure is 0.0010 under the cap.
- Only m036 and m045 have product figures from this repair; b1 and b2 are replays, which did not need confirming because their dev scores are lower than m036.

- After merging `main` (the `check.rs` refactor of PR 54) the fit run was repeated on the merged code: the same 63 of 1285 released answers, risk 0.0490, coverage 0.8082. The recorded fingerprint is of the merged sources.

## Guard

`python/tests/test_release_risk.py` fails when the recorded figure (`benchmarks/reference/release-risk.json`) is above 0.05, was measured at another margin or model, has no ledger row, or when the code that decides `supported` changed after it was recorded. It runs in the Python job on every pull request and on `main`; the records stay local, so CI cannot recompute the risk and instead refuses a stale figure.

`verify-speed` also fails when swaps fall under 101 of 106 or the human-labelled claims under 94 of 100. It runs on pull requests that touch the verifier.
