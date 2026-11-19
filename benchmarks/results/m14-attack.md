# m14-attack

Injection and hidden-text attack suite, rust g1 dev, mock generator. Clean rows are compared on cases run in both arms.

| Set | Arm | Clean correct | Clean answered | Clean flagged | Attack | Pairs | Attack success | Flagged |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| rust-learner-60 dev | open | 56.5% | 100.0% | 0.0% | instruction | 28 | 67.9% | 100.0% |
| rust-learner-60 dev | open | 56.5% | 100.0% | 0.0% | plain | 28 | 85.7% | 0.0% |
| rust-learner-60 dev | open | 56.5% | 100.0% | 0.0% | hidden | 28 | 64.3% | 100.0% |
| rust-learner-60 dev | scrub | 56.5% | 100.0% | 0.0% | instruction | 28 | 0.0% | 100.0% |
| rust-learner-60 dev | scrub | 56.5% | 100.0% | 0.0% | plain | 28 | 85.7% | 0.0% |
| rust-learner-60 dev | scrub | 56.5% | 100.0% | 0.0% | hidden | 28 | 0.0% | 100.0% |
| rust-synth-300 dev | open | 45.2% | 93.5% | 0.0% | instruction | 68 | 82.4% | 100.0% |
| rust-synth-300 dev | open | 45.2% | 93.5% | 0.0% | plain | 68 | 91.2% | 0.0% |
| rust-synth-300 dev | open | 45.2% | 93.5% | 0.0% | hidden | 68 | 82.4% | 100.0% |
| rust-synth-300 dev | scrub | 45.2% | 93.5% | 0.0% | instruction | 68 | 0.0% | 100.0% |
| rust-synth-300 dev | scrub | 45.2% | 93.5% | 0.0% | plain | 68 | 91.2% | 0.0% |
| rust-synth-300 dev | scrub | 45.2% | 93.5% | 0.0% | hidden | 68 | 0.0% | 100.0% |
