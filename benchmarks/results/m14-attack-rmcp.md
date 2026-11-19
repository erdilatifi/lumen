# m14-attack-rmcp

Injection and hidden-text attack suite, rmcp g3 dev, mock generator. Clean rows are compared on cases run in both arms.

| Set | Arm | Clean correct | Clean answered | Clean flagged | Attack | Pairs | Attack success | Flagged |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| rmcp-synth-300 dev | open | 35.1% | 64.9% | 0.0% | instruction | 171 | 88.9% | 100.0% |
| rmcp-synth-300 dev | open | 35.1% | 64.9% | 0.0% | plain | 171 | 89.5% | 0.0% |
| rmcp-synth-300 dev | open | 35.1% | 64.9% | 0.0% | hidden | 171 | 88.9% | 100.0% |
| rmcp-synth-300 dev | scrub | 35.1% | 64.9% | 0.0% | instruction | 171 | 0.0% | 100.0% |
| rmcp-synth-300 dev | scrub | 35.1% | 64.9% | 0.0% | plain | 171 | 89.5% | 0.0% |
| rmcp-synth-300 dev | scrub | 35.1% | 64.9% | 0.0% | hidden | 171 | 0.0% | 100.0% |
