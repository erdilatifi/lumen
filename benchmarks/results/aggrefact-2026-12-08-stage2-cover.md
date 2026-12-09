# Grounding stage 2: set-cover premise on LLM-AggreFact dev

System `probe@47760a509a5a550230c445d2aa533b4d5d746234`, run 47967179576, harness commit c901f016b915194831f061b2113b69d515308802. 9585 claims. The test split was not read.

## Verdict

Stop: no Rust port. Failed: swaps.

| rule | passed |
| --- | --- |
| M57 keep rule, gain | yes |
| M57 keep rule, p50 | yes |
| admission | yes |
| swaps | no |

## Pooled

- AUROC, mean of subsets: M57 0.7207, cover alone 0.7416, max 0.7411; gain +0.0204 (95% bootstrap +0.0148 to +0.0264).
- AUROC, mean of the four summarisation subsets: M57 0.6398, max 0.6785.
- BAcc: M57 65.78, M57 or cover 68.42; gain +2.64 points (95% bootstrap +2.06 to +3.22).
- M57: supported kept 45.7%, unsupported caught 89.6%.
- M57 or cover: supported kept 56.2%, unsupported caught 86.6%.
- I(Y; cover_score \| M57 score): 0.0325 bits (95% 0.0251 to 0.0409); admission needs a lower bound above 0.005.
- Latency, M57 p50: 168 ms.
- Latency, cover call p50: 63 ms.
- Latency, M57 plus cover p50: 241 ms.
- Latency is measured with the cover call on every claim, so it bounds the gated path from above.
- Swaps (run 47967179576): M57 100 of 106, M57 or cover 99 of 106; required 101.
- Swaps claim w085 (name-near) passes only through the cover premise: score 0.001, cover_score 0.980.

## By subset

| subset | claims | AUROC M57 | AUROC cover | AUROC max | BAcc M57 | BAcc M57 or cover |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| AggreFact-CNN | 459 | 0.551 | 0.639 | 0.628 | 52.8 | 59.5 |
| AggreFact-XSum | 777 | 0.679 | 0.688 | 0.692 | 56.9 | 60.4 |
| ClaimVerify | 1000 | 0.824 | 0.833 | 0.829 | 77.6 | 78.7 |
| ExpertQA | 1000 | 0.541 | 0.557 | 0.543 | 54.4 | 54.7 |
| FactCheck-GPT | 1000 | 0.803 | 0.810 | 0.804 | 66.9 | 67.5 |
| Lfqa | 1000 | 0.857 | 0.873 | 0.874 | 78.5 | 81.1 |
| RAGTruth | 1000 | 0.710 | 0.724 | 0.732 | 65.8 | 67.8 |
| Reveal | 1000 | 0.913 | 0.911 | 0.917 | 83.4 | 83.4 |
| TofuEval-MediaS | 1000 | 0.648 | 0.663 | 0.668 | 60.9 | 64.0 |
| TofuEval-MeetB | 1000 | 0.682 | 0.737 | 0.725 | 63.9 | 68.7 |
| Wice | 349 | 0.720 | 0.723 | 0.741 | 62.4 | 66.8 |

BAcc counts a claim as supported when M57 says so, or, in the combined rule, when the same verifier says so on the set-cover premise alone. The premise holds at most 4 sentences; the verifier truncates it to its own input limit.
