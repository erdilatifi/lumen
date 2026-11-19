# judge-claims-human-adjudicated-groq-oss

100 claims judged by openai/gpt-oss-120b with `configs/prompts/judge.md`, compared with labels from human-adjudicated.

| κ 3-class | κ supported vs not | Malformed replies | Evidence not in passage |
| --- | --- | --- | --- |
| 0.829 [0.725, 0.921] n=100 | 0.791 [0.658, 0.899] n=100 | 0 | 4 |
