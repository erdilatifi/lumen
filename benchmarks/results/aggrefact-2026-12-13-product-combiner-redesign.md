# Product combiner: leave-one-subset-out on LLM-AggreFact dev

System `lumen@3dbf54a574be0fc2c9eb2f18e00301d3796980de`, runs 48291373993, 9585 claims. The test split was not read. Rule: `docs/prereg/2026-12-09-ship-combiner.md`.

## Verdict

Stop: the weights file is not committed.

- AUROC, mean of held-out subsets: score 0.7371, combined 0.7784; gain +0.0413; needed +0.01.
- BAcc: product verdict 68.20, combined 68.59; gain +0.39; needed +0.5; worst subset -0.67 (allowed -2).

## By held-out subset

| subset | claims | AUROC score | AUROC combined | BAcc product | BAcc combined | inputs |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| AggreFact-CNN | 459 | 0.605 | 0.685 | 58.7 | 61.7 | score, novel_number, novel_mass |
| AggreFact-XSum | 777 | 0.693 | 0.749 | 60.9 | 60.9 | score, novel_number, novel_mass |
| ClaimVerify | 1000 | 0.824 | 0.872 | 78.0 | 78.3 | score, novel_number, novel_mass |
| ExpertQA | 1000 | 0.543 | 0.580 | 54.8 | 54.8 | score, novel_number, novel_mass |
| FactCheck-GPT | 1000 | 0.803 | 0.805 | 67.6 | 67.6 | score, novel_number, novel_mass |
| Lfqa | 1000 | 0.870 | 0.915 | 80.1 | 80.3 | score, novel_number, novel_mass |
| RAGTruth | 1000 | 0.717 | 0.787 | 67.1 | 67.4 | score, novel_number, novel_mass |
| Reveal | 1000 | 0.913 | 0.909 | 83.2 | 83.2 | score, novel_number, novel_mass |
| TofuEval-MediaS | 1000 | 0.667 | 0.680 | 64.1 | 63.4 | score, novel_number, novel_mass |
| TofuEval-MeetB | 1000 | 0.724 | 0.757 | 68.3 | 68.6 | score, novel_number, novel_mass |
| Wice | 349 | 0.748 | 0.823 | 67.2 | 68.1 | score, novel_number, novel_mass |

## Model fitted on all of dev (standardised coefficients)

Gate admitted: score, novel_number, novel_mass. L2 penalty 0.001.

intercept +0.043, score +0.635, novel_number -0.317, novel_mass -0.499. Cuts: t_low 0.0000, t_high 0.7949.
