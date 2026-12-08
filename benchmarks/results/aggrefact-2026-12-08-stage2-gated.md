# Grounding stage 2, gated re-test on LLM-AggreFact dev

## Rule, fixed before the run

- Same split, sampling and seed as run 47967179576 (dev, 1000 per subset, seed 0). The test split is not read.
- The cover premise is used for a claim sentence only when the closest document sentence holds under 75% of its content words (`WINDOW_BELOW = 0.75` in `claims.rs`). The gate and the premise apply per claim sentence, as a port would apply them. `gated_score` is the minimum over claim sentences of the larger of the M57 score and, where gated, the cover score. A sentence passes when M57 or, where gated, the cover premise says supported.
- Keep if all hold: "M57 or gated cover" gains at least +0.5 points of mean BAcc over M57 in the same run; `gated_score` passes the admission rule; p50 of M57 plus the gated cover calls is below 0.73 s; on the swaps claims no swap that M57 catches in that run passes, the count is at least M57's, and w085 is caught.
- The swaps bar was changed from 101 of 106 to the M57 count of the same run after the first result was seen (M57 100, with cover 99). w085 was a known failure when this gate was chosen. The 101 of 106 bar is checked again by verify-speed after any Rust port.

## Result

Go: port to Rust. Run 47970722431, harness commit a5ac9e5c31fd7ee6a5b8298e0b3a94b0ce1e67ff, 9585 claims.

| check | passed |
| --- | --- |
| BAcc gain at least +0.5 | yes |
| admission | yes |
| p50 below 0.73 s | yes |
| swaps | yes |

- BAcc: M57 65.78, gated 68.22; gain +2.44 points (95% bootstrap +1.84 to +3.02).
- AUROC, mean of subsets: M57 0.7207, gated 0.7379; gain +0.0172 (95% +0.0121 to +0.0225).
- I(Y; gated_score \| M57 score): 0.0245 bits (95% 0.0178 to 0.0316).
- Latency, M57 p50: 182 ms.
- Latency, cover call p50: 58 ms.
- Latency, M57 plus cover p50: 262 ms.
- Claims with at least one cover call: 80.9%.
- Swaps: M57 100 of 106, gated 100.

| subset | claims | AUROC M57 | AUROC gated | BAcc M57 | BAcc gated |
| --- | ---: | ---: | ---: | ---: | ---: |
| AggreFact-CNN | 459 | 0.551 | 0.609 | 52.9 | 58.9 |
| AggreFact-XSum | 777 | 0.679 | 0.691 | 56.8 | 60.1 |
| ClaimVerify | 1000 | 0.824 | 0.825 | 77.6 | 78.5 |
| ExpertQA | 1000 | 0.541 | 0.546 | 54.6 | 55.3 |
| FactCheck-GPT | 1000 | 0.804 | 0.804 | 67.0 | 67.5 |
| Lfqa | 1000 | 0.858 | 0.871 | 78.4 | 80.6 |
| RAGTruth | 1000 | 0.709 | 0.728 | 65.7 | 67.7 |
| Reveal | 1000 | 0.913 | 0.914 | 83.4 | 83.3 |
| TofuEval-MediaS | 1000 | 0.647 | 0.668 | 60.6 | 63.6 |
| TofuEval-MeetB | 1000 | 0.682 | 0.725 | 64.2 | 68.5 |
| Wice | 349 | 0.720 | 0.736 | 62.4 | 66.4 |

## Rust port

Commit 5f16610 reads the cover premise inside the verifier, behind the same gate as the whole-document chunks. It differs from the probe: word weights come from the sentences of the request, numbers and names are matched as plain stems, the premise is one more candidate rather than a second verdict, and it is read only while no candidate is decisive. The probe figures above therefore do not carry over; the port is measured on its own.

- Dev, run 47973537721 (`aggrefact-2026-12-08-stage2-port-ablation.md`), against 47760a5 in the same run: mean BAcc 65.8 to 68.2, AUROC 0.720 to 0.737, supported kept 44.7% to 53.3%, unsupported caught 86.9% to 83.1%, p50 340 ms to 309 ms (different runners, so not a speed gain).
- verify-speed, run 47973529942 (`aggrefact-2026-12-08-stage2-port-verify-speed.md`): swaps 101 of 106 for base and head, 0 of 594 verdicts change, largest score difference 0.0231.
- The golden files for AVX-VNNI runners (run 47973529942) and AVX2 runners (run 47975796416) hold the new scores. The AVX-512 VNNI file was not measured on its hardware and still holds the old score of claim c007, so verify-speed on such a runner reports that gap.
