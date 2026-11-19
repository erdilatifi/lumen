# m14-drift-rmcp

Negative control: two halves of m12-b rmcp dev.

| Control | Kind | Signal | Statistic | p | Alarm | Detail |
| --- | --- | --- | --- | --- | --- | --- |
| negative: two halves of the reference | query | question embeddings MMD | -0.0010 | 0.723 | no | permutation p over 500 |
| negative: two halves of the reference | retrieval | top_score KS | 0.0584 | 0.995 | no | Jensen-Shannon distance 0.221 |
| negative: two halves of the reference | retrieval | gap KS | 0.1233 | 0.411 | no | Jensen-Shannon distance 0.279 |
| negative: two halves of the reference | quality | abstention rate EWMA | -0.0167 | — | no | within control limits |
| negative: two halves of the reference | quality | abstention rate CUSUM | -0.0167 | — | no | within control limits |
| negative: two halves of the reference | quality | confidence EWMA | 0.0425 | — | no | within control limits |
| negative: two halves of the reference | quality | confidence CUSUM | 0.0425 | — | no | within control limits |
