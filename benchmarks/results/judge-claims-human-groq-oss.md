# judge-claims-human-groq-oss

100 claims judged by openai/gpt-oss-120b with `configs/prompts/judge.md`, compared with labels from human.

| κ 3-class | κ supported vs not | Malformed replies | Evidence not in passage |
| --- | --- | --- | --- |
| 0.549 [0.422, 0.673] n=100 | 0.791 [0.662, 0.900] n=100 | 0 | 4 |
