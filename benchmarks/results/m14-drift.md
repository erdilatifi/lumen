# m14-drift

Negative control: two halves of m11-b rust dev. Positive control: rmcp g3 dev questions (m12-b) against the rust reference. Lab rows are put in case-id hash order; control limits are bootstrapped from the reference at alpha 0.01.

| Control | Kind | Signal | Statistic | p | Alarm | Detail |
| --- | --- | --- | --- | --- | --- | --- |
| negative: two halves of the reference | query | question embeddings MMD | -0.0041 | 0.952 | no | permutation p over 500 |
| negative: two halves of the reference | retrieval | top_score KS | 0.1250 | 0.822 | no | Jensen-Shannon distance 0.327 |
| negative: two halves of the reference | retrieval | gap KS | 0.1875 | 0.333 | no | Jensen-Shannon distance 0.344 |
| negative: two halves of the reference | quality | abstention rate EWMA | -0.1250 | — | no | within control limits |
| negative: two halves of the reference | quality | abstention rate CUSUM | -0.1250 | — | no | within control limits |
| negative: two halves of the reference | quality | confidence EWMA | -0.0049 | — | no | within control limits |
| negative: two halves of the reference | quality | confidence CUSUM | -0.0049 | — | no | within control limits |
| m12-b rmcp:rmcp-synth-300 | query | question embeddings MMD | 0.0553 | 0.002 | yes | permutation p over 500 |
| m12-b rmcp:rmcp-synth-300 | retrieval | top_score KS | 0.1804 | 0.0257 | no | Jensen-Shannon distance 0.288 |
| m12-b rmcp:rmcp-synth-300 | retrieval | gap KS | 0.1194 | 0.296 | no | Jensen-Shannon distance 0.206 |
| m12-b rmcp:rmcp-synth-300 | quality | abstention rate EWMA | 0.2375 | — | yes | crossed its bootstrap 99% limit at live question 20 |
| m12-b rmcp:rmcp-synth-300 | quality | abstention rate CUSUM | 0.2375 | — | yes | crossed its bootstrap 99% limit at live question 20 |
| m12-b rmcp:rmcp-synth-300 | quality | confidence EWMA | -0.1919 | — | yes | crossed its bootstrap 99% limit at live question 5 |
| m12-b rmcp:rmcp-synth-300 | quality | confidence CUSUM | -0.1919 | — | yes | crossed its bootstrap 99% limit at live question 8 |
