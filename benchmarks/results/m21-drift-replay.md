# M21 drift on replayed traffic

This is a replay, not live traffic. Dev-tier questions were sent one by one to a running server in a seeded Poisson arrival order. The drift charts were then run on the answer traces that server stored, read back through `GET /v1/traces` in the order they arrived. No real user asked these questions.

Built by `lumen-lab drift-replay`; raw rows with timestamps in `benchmarks/drift/m21-drift-replay.json`.

## Setup

- Server: the debug build with the M21 changes, on a copy of the lab data directory, port 7713, lite profile, mock generator, verification on. The owner's server on 7700 only supplied the eval sets, read with GET.
- Questions: rust dev tier (rust-synth-300 and rust-learner-60, split g1), 96 distinct questions, split by hash into two halves of 48. Intruders: rmcp dev tier (rmcp-synth-300, split g4).
- Three phases, each read back from the traces and checked against the sent questions in order:
  1. calibration: one half (48 questions).
  2. negative: the other half (48), the same kind of traffic.
  3. creep: 120 questions. The chance that a question is an rmcp intruder grows linearly from 0 to 80% over the stream. 53 of the 120 were intruders, 12 of them in the first 56.
- Signals are recomputed from each trace's hits with the server's rule (rerank scores if any, else dense; top and top − second). They match the stored `top_score` in all 216 traces.
- Schedule: mean rate 1 per second, seed 7. The client sends one question at a time. Rust answers took about 1.5 s on the debug build, so the first two phases ran behind the schedule (mean lag 16 s, max 31 s; mean gap between arrivals 1.6 s and 1.5 s). Intruders abstain quickly, so the creep phase kept to the schedule (mean lag 0.14 s, mean gap 1.0 s). The charts use arrival order, not time, so the lag does not change them.

## Calibration half against the other two phases

| Control | Signal | Statistic | p | Alarm | Detail |
| --- | --- | --- | --- | --- | --- |
| negative | question embeddings MMD | −0.0013 | 0.641 | no | |
| negative | top_score KS | 0.146 | 0.652 | no | |
| negative | gap KS | 0.167 | 0.480 | no | |
| negative | abstention EWMA and CUSUM | −0.042 | — | no | within limits |
| negative | confidence EWMA and CUSUM | +0.014 | — | no | within limits |
| creep | question embeddings MMD | 0.0158 | 0.002 | yes | |
| creep | top_score KS | 0.450 | 9.6e-07 | yes | |
| creep | gap KS | 0.308 | 0.002 | yes | |
| creep | abstention CUSUM | +0.350 | — | yes | first crossed at question 56 |
| creep | abstention EWMA | +0.350 | — | yes | first crossed at question 61 |
| creep | confidence EWMA and CUSUM | −0.111 | — | yes | first crossed at question 56 |

- The negative control raised no alarm. Every signal alarmed under creep.
- The charts first alarmed at creep question 56, when 12 intruders had arrived (about 21% of the stream so far).
- In the creep phase, intruders abstained 98.1% of the time with mean top score 0.677. Rust questions abstained 7.5% of the time with mean top score 0.781.

## The path for real traffic

`lumen-lab drift-traces --reference <trust run> --sets <collection:set ...> --since <epoch ms>` reads served answers from a server's traces in arrival order and compares them with the trust run that the calibration was fit on. It was run once on the 216 replayed traces against run `m16-b` (rust dev):

| Signal | Statistic | p | Alarm | Detail |
| --- | --- | --- | --- | --- |
| question embeddings MMD | −0.0031 | 0.998 | no | |
| top_score KS | 0.228 | 0.002 | yes | |
| gap KS | 0.134 | 0.168 | no | |
| abstention CUSUM | +0.206 | — | yes | first crossed at question 152 |
| abstention EWMA | +0.206 | — | yes | first crossed at question 181 |
| confidence CUSUM | −0.066 | — | yes | first crossed at question 152 |
| confidence EWMA | −0.066 | — | yes | first crossed at question 157 |

- No chart crossed during the first 96 questions, which are plain rust traffic. The first crossing, at question 152, is creep question 56, the same point as in the replay's own comparison.
- The question MMD does not alarm here. 163 of the 216 served questions are questions from the reference run itself, so the intruders are a quarter of the live sample.

## Limits

- Replayed, not live: the questions are model-written and learner-written dev questions in a seeded order, sent by one client. Real traffic has repeats, bursts, many clients and topic shifts that this replay does not model.
- Lab runs and real API calls both show origin `api` in traces. On a server that also runs lab jobs, use `--since` and a collection with no lab traffic.
- `GET /v1/traces` returns at most the newest 500 traces of a collection. Longer windows must be read in parts as they arrive.
- When a deployment has real query traffic, run `lumen-lab drift-traces` on it against the trust run used for its calibration, and replace this replay with that result.
