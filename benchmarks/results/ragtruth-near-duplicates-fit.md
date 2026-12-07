# RAGTruth QA: near-duplicate questions and passages across groups

- Date: 2026-12-07
- Commit: `0ffa46073709eb990d460273bd6ae7727bc55066` (working tree had changes)
- Command: `lumen-lab near-duplicates --exports ragtruth-fit.jsonl`
- Splits read: fit (1590 answers); 264 question groups
- Judge for candidate question pairs: `groq/qwen/qwen3.8-27b`. Label type: model-judged.

Grouping joins sources with the same normalised question or one identical passage. This scan looks for what that misses. Question pairs from different groups are scored by TF-IDF cosine over character 3-grams; pairs at 0.4 or more go to the judge, which says whether one correct answer answers both. Passage pairs from different groups are scored by Jaccard over 5-word shingles; pairs at 0.5 or more count as lightly edited copies. No label, answer or verifier score is read.

## Question pairs across groups

| Cosine at least | Pairs |
| --- | --- |
| 0.3 | 220 |
| 0.5 | 15 |
| 0.7 | 1 |
| 0.9 | 0 |

Pairs scored: 34979. Sent to the judge: 70. Judged the same question: 0, joining 0 of 264 groups (0.0%).
Judge gave no verdict: 0.

| Pair | Cosine | Same | Where |
| --- | --- | --- | --- |
| `14309` / `14431` | 0.739 | False | within fit |
| `15117` / `15262` | 0.698 | False | within fit |
| `14325` / `14460` | 0.648 | False | within fit |
| `15575` / `12325` | 0.643 | False | within fit |
| `15242` / `15506` | 0.577 | False | within fit |
| `14311` / `15262` | 0.574 | False | within fit |
| `14311` / `15117` | 0.563 | False | within fit |
| `15230` / `15295` | 0.556 | False | within fit |
| `15376` / `15536` | 0.548 | False | within fit |
| `15445` / `12455` | 0.548 | False | within fit |
| `14325` / `15117` | 0.548 | False | within fit |
| `14430` / `12455` | 0.537 | False | within fit |
| `14431` / `15262` | 0.530 | False | within fit |
| `14430` / `15445` | 0.524 | False | within fit |
| `14431` / `15117` | 0.501 | False | within fit |
| `14311` / `14431` | 0.499 | False | within fit |
| `14309` / `15117` | 0.492 | False | within fit |
| `14325` / `15376` | 0.485 | False | within fit |
| `15105` / `15489` | 0.479 | False | within fit |
| `14325` / `15262` | 0.478 | False | within fit |
| `14460` / `15539` | 0.475 | False | within fit |
| `14309` / `15262` | 0.475 | False | within fit |
| `15167` / `15175` | 0.473 | False | within fit |
| `12321` / `12379` | 0.472 | False | within fit |
| `12390` / `12455` | 0.471 | False | within fit |
| `15102` / `15109` | 0.464 | False | within fit |
| `15445` / `12390` | 0.462 | False | within fit |
| `15175` / `12455` | 0.459 | False | within fit |
| `14305` / `15100` | 0.456 | False | within fit |
| `15175` / `15406` | 0.455 | False | within fit |
| `14430` / `12390` | 0.454 | False | within fit |
| `14460` / `15117` | 0.452 | False | within fit |
| `15262` / `12348` | 0.451 | False | within fit |
| `14405` / `12455` | 0.447 | False | within fit |
| `14390` / `15407` | 0.446 | False | within fit |
| `14430` / `15175` | 0.445 | False | within fit |
| `14383` / `15445` | 0.445 | False | within fit |
| `14405` / `15445` | 0.444 | False | within fit |
| `14309` / `14311` | 0.444 | False | within fit |
| `15263` / `15573` | 0.444 | False | within fit |
| `15117` / `12348` | 0.444 | False | within fit |
| `15167` / `12455` | 0.443 | False | within fit |
| `15175` / `12390` | 0.442 | False | within fit |
| `15125` / `15164` | 0.439 | False | within fit |
| `15167` / `15406` | 0.439 | False | within fit |
| `15175` / `15445` | 0.438 | False | within fit |
| `14460` / `15262` | 0.430 | False | within fit |
| `14396` / `12365` | 0.428 | False | within fit |
| `14430` / `15167` | 0.428 | False | within fit |
| `15131` / `12325` | 0.427 | False | within fit |
| `15167` / `12390` | 0.427 | False | within fit |
| `14405` / `14430` | 0.426 | False | within fit |
| `15406` / `12455` | 0.426 | False | within fit |
| `15102` / `12347` | 0.424 | False | within fit |
| `15167` / `15445` | 0.423 | False | within fit |
| `12273` / `12359` | 0.420 | False | within fit |
| `15246` / `12455` | 0.416 | False | within fit |
| `15347` / `12455` | 0.416 | False | within fit |
| `14383` / `12455` | 0.414 | False | within fit |
| `14430` / `15406` | 0.412 | False | within fit |
| `15406` / `12390` | 0.409 | False | within fit |
| `14406` / `15278` | 0.409 | False | within fit |
| `15347` / `15445` | 0.406 | False | within fit |
| `15230` / `12279` | 0.406 | False | within fit |
| `15246` / `15445` | 0.406 | False | within fit |
| `14467` / `15342` | 0.406 | False | within fit |
| `15406` / `15445` | 0.406 | False | within fit |
| `15119` / `15175` | 0.404 | False | within fit |
| `15109` / `12347` | 0.403 | False | within fit |
| `15347` / `12390` | 0.402 | False | within fit |

## Passage pairs across groups

| Jaccard at least | Pairs |
| --- | --- |
| 0.3 | 0 |
| 0.5 | 0 |
| 0.7 | 0 |
| 0.9 | 0 |

Pairs sharing at least one shingle: 204. Near copies (Jaccard 0.5 or more): 0, joining 0 of 264 groups.

Where the pairs fall: none (passages); none (questions judged the same).
