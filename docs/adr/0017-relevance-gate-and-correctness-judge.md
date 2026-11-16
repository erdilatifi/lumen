# 0017. Relevance gate on supported claims, and a lexical correctness judge in the lab

Status: accepted (built 2026-11-16)

## Context

After M7 (`docs/devlog/M7.md`) two gaps remained:

- **Supported but off-question answers.** Exact-quote support (ADR 0015) makes any copied sentence supported, relevant or not. On held-out, 5 of 45 out-of-scope questions were answered, and 16 of 18 rust-synth questions labelled unanswerable were answered with sentences that are true of the corpus but answer a neighbouring question.
- **No wrong-answer measure.** "Citing gold" only checks that a cited span overlaps the gold span. An answer can cite another chunk and still be right, or cite gold and stop short of the asked detail. There was no rate of wrong answers to report or to trade against false abstains.

## Decision

1. **Relevance gate.** When `verify.relevance_min` is set and verification runs, the pipeline's rerank cross-encoder scores (question, claim) for each claim the verifier marks `Supported`, with citations stripped. Scoring runs in the same blocking task as verification, in order, and stops once one claim reaches the threshold. If no supported claim reaches `relevance_min`, the answer is withdrawn with `AbstainReason::OffTopic`. The best score is sent on `Done` as `relevance`. All three shipped pipelines set `relevance_min: 0.05`, chosen on the dev split only.
2. **Correctness judge (lab only).** `lumen_lab.correctness` marks an answered question correct when it cites the gold span, or when its terms recall at least 0.7 of the reference answer's terms, or when one of its sentences (at least four content terms) draws at least 0.8 of its terms from a gold anchor passage. `wrong_rate` counts wrong answers to answerable questions plus any answer to an unanswerable question, over all answers. On 30 hand-labelled dev answers the judge agreed with the label 27 times.
3. **Embed batching.** The embed batcher drains jobs already queued and waits for its window only when more than one is waiting; a lone query is embedded at once. Retrieval embeds its query rewrites concurrently.

## Alternatives

- **Lexical question coverage** (share of question content terms present in the answer). At 0.3 on dev it dropped 6 correct answers and 14 wrong ones and caught 2 unanswerables; synthetic questions paraphrase their source, so overlap is a weak signal.
- **Expected answer type** (a number asked, a number given). Dropped 9 correct answers to catch 3 unanswerables on dev.
- **An LLM judge for correctness.** Would need a hosted provider and sending corpus text out, or a local LLM, which this machine does not run.
- **A higher relevance threshold.** 0.08 removed 3 more wrong answers on rust-synth dev but raised false abstains further; 0.05 kept every correct dev answer.

## Consequences

- The gate catches questions whose evidence is about something else (out-of-scope, learner unanswerables). It does not catch on-topic answers that miss the asked detail: the cross-encoder scores those high (0.6 to 0.99). That case needs the generator to refuse, which the extractive mock never does.
- The judge is lexical. It undercounts correct paraphrases and can pass an answer that restates the reference's terms without the asked value; the 90% agreement figure bounds how far its rates should be trusted.
- Relevance scoring adds one cross-encoder pass per supported claim until one passes, usually one pass.

## As built

Held-out, second read, against `m7-heldout` rescored with the judge (`benchmarks/results/m8-heldout.md`, `docs/devlog/M8.md`):

- Wrong-answer rate: rust-learner 57.1% to 55.6%, rust-synth 68.1% to 67.7%, rmcp 57.7% to 52.5%.
- Unanswerable answered: learner 3/5 to 1/5, rust-synth 16/18 to 15/18, rmcp 9/16 to 7/16; out-of-scope 5/45 to 2/45.
- False abstains: rust-synth 5.4% to 16.1%, rmcp 24.8% to 37.6%, learner unchanged at 0%. The gate withdrew 21 answers to answerable questions; by the judge 17 were wrong and 4 were right. On dev it withdrew none that were right, so held-out is where the cost showed.
- Engine time p50 (total minus simulated generation): learner 33 to 15 ms, rust-synth 27 to 16 ms, rmcp 56 to 23 ms; p95 247 to 109, 130 to 121 and 403 to 154 ms. Embed p50 fell from 21 to 26 ms to 9 to 11 ms. Relevance scoring adds about 9 ms at the verify median.

The target of no false abstains above baseline is not met. The gate stays on because most of what it withdraws is wrong; `relevance_min: null` restores M7 behaviour.
