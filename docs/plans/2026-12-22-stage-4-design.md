# Stage 4 design: does repair earn its place

Written on 2026-12-22. Docs and one power script only: nothing else here is built. The scored test is fixed in `docs/prereg/2026-12-22-repair.md`. Scope and bars come from Stage 4 of `2026-12-20-next-level-build.md` and from `2026-12-20-next-level-targets.md`. No bar is changed.

Numbers marked **(estimate)** come from planning work on dev-tier data or from simulation. They choose the design. They are not results.

## What is wrong today

| Problem | Where |
| --- | --- |
| Repair is built and guarded, but nothing shows that it helps, so it is off | `verify.repair` in `crates/lumen-core/src/config.rs`, ADR 0024 |
| Every repair test uses scripted model replies. No run has used a real generator | `crates/lumen-server/tests/repair.rs` |
| P-B13 names the B11 judge, which has not run | `docs/prereg/2026-12-13-beat-the-market.md` |
| No tool replays one draft through several repair settings | `Repairing` and `SentenceChecker` are private to `lumen-server` |
| The prediction-powered interval treats sentences as independent, but sentences of one answer are related | `crates/lumen-stats/src/ppi.rs` |
| The judge's code is pinned, its weights are not | `benchmarks/aggrefact/run.py` |

## What limits the gain

Repair runs only on released answers, after the decision to answer or abstain. It can only bring back sentences that were dropped inside those answers. The gain can therefore never exceed the share of all draft sentences that is dropped there. This share is called the **headroom** below.

- On saved dev-tier answers of a strong hosted model, 6 sentences out of about 114 were dropped inside shown answers: headroom about 5% **(estimate)**. On such drafts +0.05 needs a nearly perfect repair, and +0.15 is impossible.
- The quote finder proposes a quote for 130 of 270 partial or unsupported sentences in the blind claim audit, 48% **(estimate)**. This is an upper limit: the checker and the relevance judge were not applied, and the sentence stood in for the question.
- A generator of 4B parameters or less should make more mistakes, which raises headroom, but it should also abstain more. Its headroom is not known.

So the benefit bar needs roughly a headroom of 10% with half of the dropped sentences repaired correctly, or 17% with 30%.

## Chosen design

1. **Generator.** `Qwen3-4B` as `Q4_K_M`, Apache-2.0, thinking off, served by `llama-server` on a free runner. File hash and engine commit are pinned in the preregistration.
2. **Questions.** 295 of the 340 dev questions of ADR 0019, 45 new out-of-scope questions in place of the other 45, which are stored under `benchmarks/labels/` and may not be read, and 2,000 new questions over three documentation collections that no earlier question set uses: the Cargo book, the uv docs and the Kubernetes concepts pages. Stage 1b takes passages from the Kubernetes docs at another commit for its injection cases, but no questions. Another model, `granite-4.0-micro`, writes them, so the answering model does not answer its own questions. The 45 come from the Kubernetes pages (CC BY 4.0), are put to the Rust and rmcp collections, and pass two checks that the collection does not answer them. All are frozen by hash before the practice run.
3. **Practice first.** 200 more questions from separate documents measure headroom, repair yield and time per question. Bars, prompts, settings, questions and analysis code are frozen before it starts. The scored run uses the same commit, shard counts and timeouts included. The practice run can stop the stage and change nothing else.
4. **One draft, several arms.** A small proxy between Lumen and `llama-server` stores each draft and returns it to every arm. The product path stays unchanged: each arm is a normal `lumen serve` with its own `verify.repair` setting, restarted between arms so that its answer cache cannot leak. Rewrite requests carry a random code. The proxy replaces that code by a fixed word before it looks up a stored reply, so `rewrite` and `both` get the same reply to the same request. A stored reply is returned after its recorded time, so budgets behave as they did the first time.
5. **Judge.** MiniCheck-Flan-T5-Large, MIT, weights pinned. It is unrelated to the shipped checker. Its error is measured on human-labelled AggreFact dev claims before any Stage 4 sentence is scored.
6. **People.** The blind sheet of 300 sentences from the plan: 150 that `drop` releases and 150 that `quote` repairs. The judge's scores on all sentences and the labels on the sheet are combined with prediction-powered inference.
7. **Intervals.** Questions are resampled, 10,000 draws, and the estimate is recomputed in each draw. This follows PPBoot and the cluster version of Kluger et al. A bootstrap gives a zero-width interval when a sheet has no errors, so a Wilson bound from the sheet alone is computed too, and the worse of the two counts.
8. **Decisions.** Only `quote` can become the default through this run. The sheet has 150 repaired items. Shared between two candidates, it would leave `quote` with too few to meet the 0.05 bound. `both` and `rewrite` are measured with the judge alone and reported. Two verdicts are given for `quote`, at 60 s and at 8 s, so intervals are 97.5%, stricter than the plan's 95%.
9. **P-B13.** 200 rewrites on RAGTruth's train split, scored by the same judge and shown beside the bars of 90% and 95%. The QA part leaves out every question group that the RAGTruth reference set holds for lock or calibration. P-B13 names the B11 judge, which has not run, so this result does not satisfy it and `rewrite` stays off. Turning `both` on later needs P-B13 to be met as written, or the owner's written decision, and a new preregistration with a sheet of its own.
10. **Budget.** One run at 60 s records when each repair was finished. The verdict for 8 s, the product default, is computed from the repairs finished by then, with the same bars, fixed beforehand. The sheet is topped up if fewer than 100 of its repairs were finished within 8 s.
11. **Wider quote search, before the freeze.** See "What would raise the gain most".

## Power

`python benchmarks/repair/power.py` simulates one setting, seed 20261222, 300 draws per row; the full table is `benchmarks/repair/power.md`. The 2,340 questions are 295 known, 45 new out of scope and 2,000 new. It assumes a judge that accepts 80% of supported and 30% of unsupported sentences, a design effect of 1.2, 97.5% intervals, and an unsupported share of 5% in what `drop` releases. It uses a normal approximation, not the bootstrap. It covers the benefit bar, the two bounds on unsupported share and the minimum of 100 repaired sheet items, not usefulness, abstentions or injection. All of it is **(estimate)**.

| Released answers | Sentences per draft | Dropped | Repair yield | Wrong among repaired | Chance to pass, 340 questions | Chance to pass, 2,340 questions |
| --- | --- | --- | --- | --- | --- | --- |
| 75% | 1.6 | 10% | 0.7 | 1% | 0.00 | 0.00 |
| 60% | 2.5 | 20% | 0.4 | 1% | 0.00 | 0.00 |
| 60% | 2.5 | 20% | 0.7 | 2% | 0.00 | 0.91 |
| 60% | 2.5 | 30% | 0.4 | 2% | 0.00 | 0.86 |
| 60% | 2.5 | 30% | 0.4 | 5% | 0.00 | 0.28 |
| 60% | 2.5 | 30% | 0.7 | 5% | 0.02 | 0.33 |

Three conclusions:

- 340 questions are too few. No row repairs more than 85 sentences on average, so the sheet would nearly always miss its minimum of 100 repaired items.
- More questions do not rescue the first two rows. There the true gain is below 0.05, and the larger run says so clearly.
- Repaired sentences must be **better** than what `drop` releases. With equal quality (5% wrong in both) the bound of 0.05 is met in about a third of runs, because the sheet has only 150 sentences per side.

## Targets that look hard

| Target | Outlook |
| --- | --- |
| Gain of +0.05 | Open. Depends on headroom, which the practice run measures |
| Large win, +0.15 | Very unlikely. Needs 30% headroom and half of it repaired correctly |
| Upper bound of 0.05 on the gap for repaired sentences | Hard unless at most about 2% of repaired sentences are wrong. Quotes may reach it, rewrites probably not |
| 90% of rewrites judged supported (P-B13) | Hard. The judge also rejects good sentences. If it accepts 80% of supported ones, perfect rewrites score 80%. The bar stays, and the judge's error is printed beside it |
| 200 accepted rewrites | Uncertain. The guard from Stage 1b rejects many rewrites |
| 80% of repaired sentences judged helpful | Open. A quote can be true and still not answer the question. No data exists |

The most likely good outcome is `quote` on and `rewrite` off. A miss on the benefit bar is a normal outcome too, and it leaves the product as it is.

## What would raise the gain most

Gain is headroom times repair yield times the share of correct repairs. Headroom comes from the generator and the checker and should not be raised on purpose. Yield is the part that can be improved without moving a bar.

**Recommended: let `quote` look further.** Today it reads only the passages the failed sentence cites and proposes a single sentence. If the checker or the relevance judge rejects it, nothing else is tried. The finder proposed nothing for 52% of the failed sentences in the claim audit **(estimate)**. The change, with values fixed here and not tuned on any data:

- search all passages already retrieved for the answer, cited ones first;
- offer up to three candidates in order of the existing score, and release the first that passes the checker and the relevance judge;
- keep the overlap minimum of 0.5, the instruction filter and every other guard.

How much this adds is not known. The claim audit stores only cited passages, so it cannot show it. The practice run will show the yield. If yield rose from 0.4 to 0.7 at 20% dropped sentences, the true gain in the table above would rise from about 0.04 to about 0.07 **(estimate)**, from below the bar to above it.

Costs: up to three checks per failed sentence, which counts against the 8 s budget, and passages that the sentence did not cite can now be quoted, so the injection cases must run on this version. It searches no new evidence, so it is not the `retrieve` mode of P-B13. It is a product change and needs its own small pull request before the freeze.

**Second: `both`.** Rewrites can repair sentences that no quote replaces, but P-B13 keeps them off. **Not recommended:** lowering the overlap minimum. It would add quotes that are true but off the point, and the usefulness bar would suffer.

**A larger sheet** raises the chance to prove a real gain, not the gain itself: with 250 sentences per side instead of 150, the chance to pass rises from 0.91 to 0.99 at 20% dropped, yield 0.7 and 2% wrong, from 0.86 to 0.94 at 30%, 0.4 and 2%, and from 0.33 to 0.54 at 30%, 0.7 and 5% **(estimate)**. It does not help where the true gain is below the bar.

## Choices and reasons

| Choice | Options | Recommendation | Reason |
| --- | --- | --- | --- |
| Generator | Qwen3-4B, granite-4.0-micro | Qwen3-4B | Both are Apache-2.0 and fit the size limit. One is enough for the decision. The other writes the questions |
| Question count | 340, or 340 plus new ones | 340 (295 known and 45 new out of scope) plus 2,000 | See Power. The 340 also helped to set `relevance_min`, so new questions are the cleaner evidence |
| Source of new questions | The two existing corpora, or new ones | New ones | Confirm and sealed questions exist for the old corpora, and checking for overlap would mean reading them |
| Replay | Proxy, or a new entry point in the server | Proxy | It tests the product as shipped and adds no code to it |
| Repair time budget | The product's 8 s, or the maximum of 60 s | 60 s, with a second verdict for 8 s from the same run | A 4B model on a runner may need longer than 8 s for a rewrite. Quality and hardware speed are separate questions |
| Interval | `ppi_mean`, cluster-robust PPI++, or a question bootstrap | Question bootstrap | The plan asks for it, and it handles shares whose size varies by question. Broska and Howes report coverage below 60% for plain PPI++ on clustered data |
| Settings that can become default | One, two or three | `quote` only | `rewrite` and `both` are blocked by P-B13 today, and two candidates would split the sheet |
| Data for the judge's error | AggreFact dev, RAGTruth, the blind claim audit | AggreFact dev | Human labels, 11 subsets, access already set up. The claim audit has no labels yet |
| Sheet sampling | By sentence, or one per question | By sentence | One per question would favour short answers. The bootstrap handles the relation |

## Cost

Planning figures **(estimate)**: about one minute per question for retrieval, draft and checks on a four-core runner, so 2,340 questions over 20 shards take about two hours. Rewrites add time only for dropped sentences. The judge needs about 3 s per sentence, so about 3 hours for 3,500 sentences, spread over the same shards. All on free public runners. The owner labels 300 sentences once.

Nothing runs on the laptop except unit tests with scripted replies.

## Build order

Each step is one pull request, and starts only after this design is approved. The wider quote search, if approved, comes first.

1. `python/lumen_lab/repair/`: proxy, arm runner, records without document text, tests with scripted replies.
2. Statistics: question bootstrap with prediction-powered estimates, checked against `ppi_mean` on independent data and by a coverage simulation on clustered data. Blind sheet export and import.
3. Controlled set from the existing mutators, and the injection check with a real generator.
4. Judge wrapper with pinned weights and the judge-error report. Export of the 295 question texts. RAGTruth loader that refuses reserved groups and test rows, and stops the run if one appears, with its test.
5. Corpora entries, a seed option and a near-duplicate filter across files for `lumen-lab testset`, the out-of-scope check of set O with its test, question writing and freezing, the licence notice, `repair-linux.yml` with `practice` and `scored` modes. The scored mode runs on `main` only and refuses to start without the frozen hashes and a passed experiment-memory check.
6. After Stage 1b is merged: an addendum with the frozen commit and hashes, then the practice run. Then an addendum with its result, and the scored run on the same commit, on the coordinator's word.

## Dependencies

| Needs | State | Effect |
| --- | --- | --- |
| Stage 1b scored result | Running | The freeze, the practice run and the scored run wait for it, because the detector and the rewrite guard may change with it. The build does not wait |
| Shipped checker | May change in another track | The safety part is measured again on a new checker before repair stays on with it |
| B11 judge, or the owner's written acceptance of another judge | Neither exists | `rewrite` and `both` stay off. `quote` is not affected |
| Owner's labels on the sheet | After the scored run | Without them the default stays off |
| Stages 3, 5 and 6b | In progress | No shared repair code |

## Departures from the plan

1. **2,000 questions are added.** The plan asks for a power check first, and 340 questions fail it. Results are also shown for the known questions alone.
2. **45 of the plan's 340 questions are replaced.** They are the out-of-scope questions stored under `benchmarks/labels/`, a folder no stage may read. 45 new ones are written without sight of them and frozen by hash.
3. **`rewrite` and `both` cannot become the default through this run.** The plan allows it.
4. **97.5% intervals instead of 95%,** because `quote` gets two verdicts.
5. **The repair budget is 60 s in the test.** A second verdict covers 8 s, the product default, from the same run.
6. **A practice run comes first** and can end the stage before the scored run if the benefit bar is out of reach.
7. The preregistration is dated 2026-12-22, not 2026-12-21.

## Known limits

- One generator, English technical documentation, and questions written mostly by a model.
- One labeller. Agreement between people is not measured.
- A quote may be recognisable on the sheet by its style, although its origin is hidden.
- The judge sees one sentence with its passages. A quote that misleads only because its context is missing can pass the judge, so the sheet asks about it.
- The result holds for this checker and these settings.
- The proxy path does not repair, so nothing here applies to it.

## Sources

Read as abstracts and search summaries unless noted; no code or data is taken from them.

- PPBoot, Zrnic: https://arxiv.org/abs/2405.18379
- Cluster bootstrap for prediction-powered estimates, Kluger et al.: https://arxiv.org/abs/2501.18577
- Cluster-robust PPI++, Broska and Howes: https://arxiv.org/abs/2610.09601
- RARR, which judges an edit on support and on preserved meaning together: https://arxiv.org/abs/2210.08726

## Decisions needed

1. Add the 2,000 questions. Recommendation: yes.
2. Allow only `quote` as a default through this run, at 97.5%. Recommendation: yes.
3. Let the practice run stop the stage. Recommendation: yes.
4. Keep P-B13 as it is, so that `rewrite` stays off. Decided by the coordinator on 2026-12-22. MiniCheck scores 74.4 on the AggreFact test sample and B11 was planned to reach 79.6, so it would be a weaker judge. Only the owner can accept another judge.
5. Two verdicts from one run, at 60 s and at 8 s. Recommendation: yes.
6. Build the wider quote search before the freeze. Recommendation: yes.
7. For the owner: label 500 sentences instead of 300. Recommendation: yes, if the time is there. It has to be decided before the practice run and fixed in an addendum. Without a decision the sheet stays at 300, as preregistered.
