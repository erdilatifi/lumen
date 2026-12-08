# Grounding stage 5: information-gated combiner on LLM-AggreFact dev

System `probe@923adf885082ecb23e650f7a68c25f69030dfa0a`, run 48052178300, 9585 claims, leave one subset out. The test split was not read. Rule: `docs/prereg/2026-12-08-grounding-s5-combiner.md`.

## Verdict

Stop: the combiner is not ported.

- AUROC, mean of held-out subsets: score 0.7370, combined 0.7778; gain +0.0408; needed +0.01.
- BAcc: product verdict 68.20, combined 69.58; gain +1.37; worst subset -2.76 (allowed -2).
- Expected calibration error: score 0.233, combined 0.026.
- H(Y|S): score 0.861 bits, combined 0.844 bits (Fano error floor 28.4% and 27.2%).

## By held-out subset

| subset | claims | AUROC score | AUROC combined | BAcc product | BAcc combined | inputs |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| AggreFact-CNN | 459 | 0.604 | 0.672 | 58.9 | 56.2 | score, novel_number, novel_mass, cover_score |
| AggreFact-XSum | 777 | 0.693 | 0.748 | 60.9 | 64.9 | score, novel_number, novel_mass, cover_score |
| ClaimVerify | 1000 | 0.823 | 0.870 | 77.6 | 75.5 | score, novel_number, novel_mass, cover_score |
| ExpertQA | 1000 | 0.543 | 0.580 | 54.8 | 56.3 | score, novel_number, novel_mass, cover_score |
| FactCheck-GPT | 1000 | 0.803 | 0.791 | 67.5 | 69.1 | score, novel_number, novel_name, novel_mass, cover_score |
| Lfqa | 1000 | 0.870 | 0.912 | 80.2 | 83.5 | score, novel_number, novel_name, novel_mass, cover_score |
| RAGTruth | 1000 | 0.719 | 0.798 | 67.1 | 70.1 | score, novel_number, novel_mass, cover_score |
| Reveal | 1000 | 0.913 | 0.905 | 83.3 | 84.8 | score, novel_number, novel_name, novel_mass, cover_score |
| TofuEval-MediaS | 1000 | 0.667 | 0.686 | 64.2 | 63.7 | score, novel_number, novel_mass, cover_score |
| TofuEval-MeetB | 1000 | 0.724 | 0.764 | 68.4 | 70.0 | score, novel_number, novel_mass, cover_score |
| Wice | 349 | 0.748 | 0.830 | 67.2 | 71.3 | score, novel_number, novel_mass, cover_score |

## Model fitted on all of dev (standardised coefficients)

Gate admitted: score, novel_number, novel_mass, cover_score.

intercept +0.037, score +0.442, novel_number -0.328, novel_mass -0.480, cover_score +0.231.
