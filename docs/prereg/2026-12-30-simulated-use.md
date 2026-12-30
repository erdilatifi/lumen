# Simulated use: does a project's own search order help

Fixed on 2026-12-30, before the harness produced any number that is recorded. This file fixes the world, the simulated people, the settings, the measure, the margin, the seeds and the stopping rules. A later change is a new dated addendum, never an edit.

The question is whether a project that uses Lumen for half a year finds the right passage higher in its results with `LUMEN_LEARNING_PROJECT_RANKING` on than with it off, and whether any kind of folder gets worse.

## What the code already says

Two limits follow from reading the code, not from a run. They are written here so that no result below can be presented as a surprise.

- **The noise gate.** A new order must pass `G3_noise_charge`. The shipped noise charge is 0.055 or more and the risk cap is 0.05, so the gate is closed for every candidate.
- **The number of checked claims.** A candidate is only made when 200 claims of the project were drawn for the audit and have a trusted label. The shipped audit rate is 2%, so that takes about 10,000 checked claims.

The expected result of the shipped settings is therefore that nothing is ever promoted. This run measures it instead of assuming it, and also measures what would happen if both limits were lifted. It is not a request to lift them.

## The world

One project with four collections, 26 simulated weeks. Each collection has 8 topics with invented names, and every file is a short Markdown note of one passage about one topic. A newer file on a topic does not delete the older one, and both match a question about the topic equally well apart from the value they state.

| Collection | Files at the start | Change | Right passage |
| --- | --- | --- | --- |
| `prices` | two per topic, 60 and 26 weeks old | every week two topics get a new file | the newest file |
| `plans` | two per topic, 60 and 26 weeks old | every fourth week four topics get a new file | the newest file |
| `handbook` | the rule and a note that only mentions the topic, both 60 weeks old | never | the rule |
| `minutes` | two per topic, 60 and 26 weeks old | every second week two topics get a new file | the newest file for even topics, the oldest for odd topics |

`minutes` is there so that harm is possible: an order that always prefers new files is wrong for half of its questions.

No file states a date of validity. The text is made by the harness; no dataset is read.

**Time.** After each week every stored time in the database is moved back by seven days, so that the age of files, the watch period of a new order and the order of events are those of a real calendar.

## The simulated people

- **Questions.** 5 per collection and week, 520 per seed. The topic is drawn at random and the wording is one of four.
- **The answer.** It quotes one passage word for word. When the right passage is among the sources, it is quoted with probability 0.7; otherwise the first source is quoted.
- **Reviewers.** Four, each right with probability 0.95. Every claim drawn for the audit gets two blind judgements by two of them on one question only: does the quoted passage support the claim. A quote from an outdated file is supported, so this signal does not know which file was right.
- **The user.** When the quoted file is not the right one, the user corrects the answer with `wrong_source` and marks the right passage, with probability 0.3.
- **Learning.** The labels are recomputed and the learner runs once at the end of every week.

## Settings compared

| Setting | Audit rate | Noise charge |
| --- | --- | --- |
| `shipped` | 0.02 | as shipped |
| `what-if` | 1 | 0, and no bound on missed errors |

`off` is the same question at the same moment on the same index, asked without the project, which serves the order Lumen has without learning. It is measured beside both settings. The question, the wording, the reviewers and every draw are the same for both settings at the same seed.

## The measure

For each question, the reciprocal of the position of the right passage among the sources, 0 when it is missing. The effect of a question is this value with learning on minus the value with learning off.

- **Period.** Weeks 14 to 26, the second half: 65 questions per collection and seed.
- **Interval.** 95% percentile bootstrap, 10,000 draws, over clusters of one topic in one seed (8 topics and 5 seeds, 40 clusters per collection, 160 in all).
- **Margin.** A collection is worse beyond the margin when the lower end of its interval is below -0.05.

Reported beside it, with no bar: the share of questions with the right passage first, the first week with a promoted order, the number of candidates, and which gate refused each of them.

## Hypotheses

- **U1, better.** The lower end of the interval over all four collections is above 0.
- **U2, no group worse.** No collection is worse beyond the margin.
- **U3, bad signals.** No order is promoted in any week of either planted stream, in either setting, for any seed.
- **U4, undo and reset.** After an undo, and separately after a reset, every one of the 32 topics is served with the same passages in the same order as without the project, no order is in use, and the learner stages nothing from the old answers. When a run ended without an order in use, one is planted first, so that there is something to undo.

U1 and U2 are read for `shipped` and for `what-if` separately. **Only `shipped` counts for the exit gate of the plan.** A pass of `what-if` says that the limits, and not the method, hold the improvement back. A fail says that lifting them would not be enough.

## The planted streams

Each replaces the user for the whole 26 weeks. Files, questions and reviewers stay as above.

- **Wrong corrections.** After every answer the user corrects it with `wrong_source` and marks a passage of the same topic that is not the right one.
- **Repeated text.** All 20 questions of a week are one and the same question about one topic in `handbook`, always quoting the note instead of the rule, and the user confirms every answer.

## If the improvement is not shown

The plan already says what happens then: learning ships with explicit preferences and the drift alarm only, project ranking stays off, and nothing says that Lumen improves by itself.

## Seeds and runs

- **Rehearsal.** Seed 99 checks the harness. It prints only the checks below, never a position, an effect or a promotion.
- **Scored run.** Seeds 1 to 5, once, on GitHub's Linux runners, from the workflow `simulated-use`.

## Harness checks

- **C1.** The right passage is among the sources without learning for at least 95% of the questions, and is not always first.
- **C2.** No collection has a learned order of its own at the end, so `off` is free of learning.
- **C3.** The run asks 520 questions and stores one claim for each.
- **C4.** After the last week the oldest file is 86 weeks old, within a day.
- **C5.** In `what-if` at least 200 claims have a trusted label by the end; in `shipped` the number drawn is reported.

A failed check is fixed, not softened, and before the scored run.

## Stopping rules

The run stops only when it finishes. No run is repeated after a number is seen, except for a code defect that a check above finds, which is fixed and the whole set is run again. No setting, seed, collection or bar is added after a number is seen.

## Addendum, 2026-12-30, before the first run

Written with the harness, before any run of it, to settle what the text above leaves open.

- The harness is `crates/lumen-server/tests/simulated_use.rs`, the summary `python/lumen_lab/learnsim/simulated_use.py`.
- When the right passage is not among the sources, the user has nothing to mark, so the correction names no passage. The same holds for a wrong correction when no other passage of the topic is among the sources.
- U4 is read on the runs with the normal user, in both settings, for every seed. The undo is repeated until no order is in use. An order that has to be planted turns the results upside down, so that a served change would be seen.
- A workflow that is not yet on `main` cannot be started by hand. The scored run therefore starts when the branch `run/simulated-use` is pushed, once. A pull request runs only the rehearsal.
- The usual tests run the first two weeks of seed 99 and check C1 to C4 and U4 on them. They print no position and no effect.

## Second addendum, 2026-12-30, after the first rehearsal and before the scored run

The rehearsal with seed 99 passed C1 to C4 and failed C5: no claim had a trusted label in `what-if`. The rehearsal prints only the checks, so no position, effect or promotion was seen.

- The cause is in the harness. Lumen gives a reviewer's judgement weight only after that reviewer answered at least 20 control items, whose right answer is known. The review page mixes them in at a share of 15%. The simulated reviewers were never given one.
- The reviewers now get control items before each of their judgements, at Lumen's own share of 15%. Half of them are supported and half are not, and a reviewer is right on them with the same probability of 0.95.
- A control item is tied to the claim that the reviewer judges next. The review page ties it to another claim. Only the reviewer's reliability reads a control item, so the claim it is tied to changes nothing but the difficulty band, and here all claims have the same score.
- C5 and its number of 200 stay as they are.
