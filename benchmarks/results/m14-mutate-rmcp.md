# m14-mutate-rmcp

Evidence mutation testing with sham controls, rmcp g3 dev, mock generator.

| Set | Operator | Pairs | Reacts to mutation | Reacts to sham | Sign test p |
| --- | --- | --- | --- | --- | --- |
| rmcp-synth-300 dev | delete | 101 | 100.0% | 13.9% | 1.29e-26 |
| rmcp-synth-300 dev | number | 12 | 100.0% | 0.0% | 0.000488 |
| rmcp-synth-300 dev | negate | 28 | 100.0% | 0.0% | 7.45e-09 |
| rmcp-synth-300 dev | repair | 137 | 2.2% | 1.5% | 1 |
