# Next-level targets, checker track and working method

An addition to [`2026-12-20-next-level-build.md`](2026-12-20-next-level-build.md), written 2026-12-20 before any run it covers. Where the two differ on order, builder or sessions, this file applies. No threshold, floor or preregistered rule changes.

## 1. Correction to the assessment

The assessment treated a stronger checker as a late, optional stage and did not mention the checker models already trained under the earlier beat-the-market plan (branch `docs/beat-the-market-plan`, `docs/plans/2026-12-beat-the-market.md`). Those runs matter most here, because checker accuracy is where Lumen trails every rival.

| Fact | Value | Evidence |
| --- | --- | --- |
| Shipped checker, AggreFact test sample | 65.4 balanced accuracy, 0.19 s p50 | claims 81 and 82 |
| HHEM-2.1-Open | 71.9, 0.73 s | same |
| MiniCheck-RoBERTa-L | 73.2, 2.50 s | same |
| MiniCheck-Flan-T5-L | 74.4, 2.76 s | same |
| Best mean of a trained base model with shippable data (arm G, 3% flips) | 68.53 on dev-B | branch `claude/btm-batch2-train-8aaec8`, `benchmarks/results/btm-b2-runs.md` |
| Same harness, dev reference points | shipped 65.8, HHEM 69.5, MiniCheck-RoBERTa-L 70.6 | preregistration of 2026-12-13 |
| Large teacher | paused at step 18,755 of 23,590; never scored; saved state listed in its private kernel on 2026-12-20 | training notes, 2026-12-15 |

The dev-B and full-dev reference figures use different claim sets, so they show the rough distance, not a paired comparison.

## 2. What counts as beating a rival

A **win** needs both the minimum margin and a 95% interval above zero, fixed before the run. A **large win** needs the larger margin. A tie, a missing result or a win on another axis is never counted as a win. Margins already preregistered stay as they are; the large-win column is a label for reporting and does not replace a pass rule.

| Area | Strongest relevant rival | Win | Large win |
| --- | --- | --- | --- |
| Checker accuracy, laptop CPU | MiniCheck-Flan-T5-L, and FactCG's published 75.6 | at least 75.6, paired lower bound against MiniCheck above 0 | at least 78.0, same bound |
| Checker speed at that accuracy | MiniCheck-Flan-T5-L, 2.76 s p50 | p50 at most 0.73 s | p50 at most 0.28 s |
| Fast checker | HHEM-2.1-Open | at least 72.0, p50 at most 0.20 s, lower bound above 0 | at least 74.9 at the same speed |
| Redaction | best of Presidio, GLiNER and Privacy Filter models at the same precision floor | recall +0.03, lower bound above 0 | recall +0.10, lower bound above 0.05 |
| Correction | today's `drop`, and a generator's unchecked rewrite | Stage 4 rule | supported sentences released +0.15, safety rules met |
| Displayed probability | best of Platt, isotonic, Venn-Abers, beta | Stage 5 rule | none set |

**What the evidence does not support.** No published checker under 1B parameters passes 75.6; the 78 to 80 range so far needs models of 7B or more, or hosted ones. A large accuracy win on a laptop is therefore a stretch, not an expectation. The realistic large win is equal or better accuracy at several times the speed, inside a system that also corrects, redacts and refuses.

## 3. Checker track

Runs beside Stages 1 to 7, because training uses Kaggle and not the laptop. It replaces Stage 8, whose FactCG export fix becomes step C6. The preregistration of 2026-12-13 and its addenda (P-B3 to P-B12) bind unchanged.

| Step | Work | Pass | If it fails |
| --- | --- | --- | --- |
| C0 | Bring the training code, results and preregistration onto a branch from `main`; renumber the tiered-verifier record, because ADR 0022 is taken on `main` and 0024 and 0025 are reserved by the build plan; confirm the paused state, its hash and the free quota left. Commit no data and no weights. | CPU resume test passes; state found | report what is lost |
| C1 | Resume the large teacher from step 18,755. Finish the extra noise seeds. | finished run, logged | pause again at the quota limit |
| C2 | Score the teacher once on dev-B. Read the four-seed noise tolerance. | balanced accuracy at least 74.0, AUROC at least 0.812, swaps at least 101 of 106, human labels at least 94 of 100; tolerance at least 4.52% | the one permitted second data round, then one retrain; a second miss stops the track and is reported |
| C3 | Distil the accurate and fast students with soft labels from the teacher. | P-B4: accurate at least 73.0 and AUROC 0.79; fast at least 69.5; latency bounds | ship the size that passes, or none |
| C4 | Fix INT8 export. | Spearman at least 0.99, largest gap at most 0.03 | keep the sensitive layers in FP32 and measure again |
| C5 | Evidence selection, aggregation, margin, cascade. | P-B5 to P-B8, RAGTruth fit risk at most 0.05 | keep today's setting for that part |
| C6 | Optional tiers: FactCG export fix, and the self-trained GPU model. | Stage 8 rule; P-B12 | not offered |
| C7 | One read of the AggreFact test sample per final tier, paired with every rival. | section 2 | the miss is reported and the split is not read again |

**Compute.** Free Kaggle quota only, one account. Training on it is for open-source and research work; weights for a paid product need compute whose terms allow commercial use. Weights stay private. Decido-1's labels, ANLI, WANLI and all AggreFact data stay out of shipped models.

**Open owner decision.** A model that ships to users' machines can be copied from them. Training and scoring do not need the answer; shipping does.

## 4. Correction must meet the earlier rule too

P-B13 was preregistered on 2026-12-14 and still binds. Stage 4's preregistration adds its rules to the stage's own: for `rewrite`, at least 90% of 200 rewrites judged supported by the evidence and at least 95% adding no new unsupported claim. Where the two overlap, the stricter one applies. P-B13's judge has not run; until an independent judge is fixed in the preregistration, no shipped profile enables `rewrite`.

## 5. Order by value

1. Stage 1, then Stage 4: correction.
2. Stages 2 and 3: redaction.
3. The checker track, in parallel from now.
4. Stage 5, then 6 and 7.
5. Stage 9, after the checker track has passed or stopped. If a new checker ships, Stage 4's safety and Stage 5's fit are measured again on it, because both depend on the checker.

## 6. Sessions and models

Checked against Anthropic's documentation on 2026-12-20: [model configuration](https://code.claude.com/docs/en/model-config), [best practices](https://code.claude.com/docs/en/best-practices), [costs](https://code.claude.com/docs/en/costs) and [choosing a model and effort](https://claude.com/blog/claude-model-and-effort-level-in-claude-code).

- The documentation recommends Opus as the starting point for complex, multi-step work and Sonnet for well-scoped work. Precise instructions suit the smaller model; ambiguous work suits the larger one.
- The default effort for both is medium. It advises high effort when correctness depends on cases that are easy to overlook. This project keeps medium everywhere (owner rule, 2026-12-16).
- It advises a fresh session between tasks, a check that returns pass or fail, and a reviewer that has not seen the code being written and reports only gaps that affect correctness.

| Work | Builder | Why |
| --- | --- | --- |
| Stage 1 (running), 2, 6, 7 | Sonnet 5.5, medium | the plan fixes the types, rules and tests |
| Stage 3 | Opus 5.5, medium | model decoding, offsets and merging have many easily missed cases |
| Stages 4 and 5 | Opus 5.5, medium | a statistical mistake would invalidate the claim |
| Checker track C4 | Sonnet 5.5, medium | mechanical, with numeric checks |
| Checker track C0 to C3, C5 to C7 | Opus 5.5, medium | costly runs, judgement on failures |
| Stage 9 | Opus 5.5, medium | reads everything |
| Every review | Opus 5.5, medium, fresh session | independent of the builder |

Each stage starts in its own new session from the merged `main`, with a brief that names the stage, the files, the pass rule and the commands that prove it. It ends with one PR and a hand-over note of at most 40 lines. The next session reads the plan and that note, never the old conversation. Model and effort are not changed inside a session.
