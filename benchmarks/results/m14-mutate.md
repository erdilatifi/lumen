# m14-mutate

Evidence mutation testing with sham controls, rust g1 dev, mock generator.

| Set | Operator | Pairs | Reacts to mutation | Reacts to sham | Sign test p |
| --- | --- | --- | --- | --- | --- |
| rust-learner-60 dev | delete | 23 | 100.0% | 4.3% | 4.77e-07 |
| rust-learner-60 dev | number | 2 | 100.0% | 0.0% | 0.5 |
| rust-learner-60 dev | negate | 10 | 100.0% | 0.0% | 0.00195 |
| rust-learner-60 dev | repair | 11 | 0.0% | 0.0% | 1 |
| rust-synth-300 dev | delete | 63 | 98.4% | 6.3% | 6.94e-18 |
| rust-synth-300 dev | number | 7 | 100.0% | 0.0% | 0.0156 |
| rust-synth-300 dev | negate | 47 | 100.0% | 0.0% | 1.42e-14 |
| rust-synth-300 dev | repair | 38 | 0.0% | 2.6% | 1 |
