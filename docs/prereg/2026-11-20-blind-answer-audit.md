# Pre-registration: blind human audit of held-out answers

- Date: 2026-11-20
- Status: registered before any reviewer sheet was generated and before any human label exists.
- Analysis code: `lumen-lab audit-sheets` and `lumen-lab audit-analyse` (written and tested before labels are returned).
- Deviations: logged at the end of this file, dated, with the reason. Nothing above the deviations section changes after this commit.

## Why

Every answer-quality number in M23 is model-judged. An LLM judge graded the answers. The audit that corrected it was made by the AI coding assistant that ran the milestone, and it covered only the 13 answers the judge called incorrect, so judge errors in the other direction are not counted. That review found the judge's "incorrect" verdict right on 6 of 13; its recall is unknown. The README headline (2.4% / 5.0% wrong at 73% / 79% coverage) therefore has no human-verified basis.

## Questions

1. **Primary.** What is the wrong-of-returned rate of the M23 pipeline on the test split of each corpus when the labels come from two independent human reviewers, adjudicated?
2. How well does the LLM judge agree with the adjudicated human labels (confusion matrix, precision and recall of each verdict, κ)?
3. Does the M23 pipeline show more correct answers than v1 on the same questions, by human labels?
4. How often do the cited passages support the whole answer?
5. How well do the AI assistant's earlier reviews agree with the human labels (reported as a non-human rater)?

## Population

A census, not a sample: every answer shown (not abstained, no error) by four runs on the test split. 286 answers.

| Run | Corpus | Shown, labelled answerable | Shown, labelled unanswerable | Total |
| --- | --- | --- | --- | --- |
| `rust-synth-stage2-m23-test` | Rust Book and Reference (`rust-synth-300`) | 41 | 8 | 49 |
| `rust-synth-stage2` (v1, M16) | same | 25 | 4 | 29 |
| `rmcp-synth-stage2-m23-test` | rmcp (`rmcp-synth-300`) | 139 | 13 | 152 |
| `rmcp-synth-stage2` (v1, M16) | same | 51 | 5 | 56 |

The judge called 219 of these correct, 24 partial and 13 incorrect; 30 are answers to questions labelled unanswerable. Abstentions are not reviewed: a held answer shows nothing to judge.

Each answer is matched to its stored trace by question, answer text, generator, confidence and per-sentence verdicts. All 286 match exactly one set of cited sources, so the sheet can show each answer's citations as the system returned them.

### Data tier

The test split is not one tier. Of the rust test cases 15 are dev, 28 confirm, 41 sealed and 2 untiered; of rmcp 87 dev, 21 confirm, 37 sealed and 63 untiered. The confirm and sealed cases were read by M16, M23 and the assistant's review without a logged access. They are treated as burned for answer quality: no result from this audit is reported as a confirm-tier or sealed-tier result, and no pipeline change will be tuned or confirmed on them. Generating the reviewer sheets is logged as one access per tier in `benchmarks/splits/*.reads.jsonl`.

## Reviewers and blinding

- Two people, R1 and R2, label every item independently. Neither is the AI assistant; the owner names them. The owner may be one of them.
- Sheets are shuffled with seed 20261120, one order for R1 and a different one (seed 20261121) for R2, so order effects do not line up.
- A sheet shows: item id, question, the reference answer and its gold evidence when the eval set has one ("no reference" otherwise), the answer with its `[S1]` markers, and for each cited tag the document path and the cited text. It does not show the run, the pipeline version, the judge verdict, the verifier verdicts, the confidence or the assistant's review.
- The key that maps item id to run and case lives in a separate file. Reviewers are asked not to open it, the `runs/` folder or `benchmarks/labels/` until both have finished.
- Reviewers may open the source corpus (pinned revision in the sheet header) to check a claim.

## Rubric

Two fields per item, and an optional note.

**Correct** (`correct`, `partial`, `wrong`), judged against the source corpus, not against the reference:

- `correct`: answers the question asked, and every statement is true according to the corpus.
- `partial`: answers the question asked and is true, but leaves out part of what was asked, or adds a minor detail the corpus does not state.
- `wrong`: answers a different question or names a different item than the one asked about, states something the corpus contradicts, or the corpus does not answer the question at all.

**Supported** (`yes`, `partly`, `no`): do the cited passages, as shown, state everything the answer says? `partly` when at least one statement is supported and at least one is not.

Before the census each reviewer labels 5 practice items drawn from the dev split of the same runs (not part of the 286) and the two compare notes on the rubric. Practice labels are not analysed.

## Adjudication

1. κ is computed on the raw labels of R1 and R2 first, before any discussion.
2. Each disagreement is discussed by R1 and R2 with the source open; the agreed label and a one-line reason are recorded. Raw labels are kept.
3. If they cannot agree, a third person decides. If no third person is available, the stricter label stands (`wrong` over `partial` over `correct`; `no` over `partly` over `yes`), and the item is listed as unresolved.

## Measures

All intervals 95%. Every proportion is shown as k/n.

- **Wrong of returned (primary)**, per corpus, M23 run: answers adjudicated `wrong` over all shown answers, with a Wilson interval. An answer to a question labelled unanswerable counts as wrong unless it is adjudicated `correct` or `partial` (then the corpus answers the question and the label was wrong).
- **Coverage**: shown answerable over answerable. A question labelled unanswerable counts as answerable when its shown answer is adjudicated `correct` or `partial` in any run. Held questions keep their generated label, because nobody reads them; this is a stated limitation.
- **Correct of shown**: `correct` over shown, Wilson interval; `correct` or `partial` reported beside it.
- **Paired gain over v1**, per corpus, on cases both runs returned without error: discordant counts for "shown and adjudicated correct or partial" and for "shown and adjudicated wrong", exact McNemar test, and the difference in proportions with a paired bootstrap interval (10,000 resamples, seed 7). The rmcp v1 run covers 145 of 205 test questions, so rmcp pairs use those.
- **Agreement**: Cohen's κ (three classes, and `wrong` vs not) per field between R1 and R2 on raw labels, with a bootstrap interval (2,000 resamples, seed 7), and raw percent agreement. The same against the adjudicated labels for the LLM judge (`incorrect` mapped to `wrong`) and for the assistant's review where it exists.
- **Judge confusion matrix** against adjudicated labels on all 286, with precision and recall of each judge verdict and Wilson intervals.
- **Supported**: share of answers adjudicated `yes`, `partly`, `no`, per run.

## Decision rules

- The M23 target ("at most 5% wrong at 70% coverage or more") is reported as **met** on a corpus only when the adjudicated wrong-of-returned point estimate is at most 5% and coverage is at least 70%. It is reported as **shown below 5%** only when the upper Wilson bound is at most 5%. With 49 and 152 answers the second is not expected; it is stated either way.
- The paired gain is called significant when its Holm-adjusted p is below 0.05. The family is the four McNemar tests (two outcomes, two corpora). Holm is used, not BH.
- The README answer-quality line is replaced by the adjudicated human numbers, whatever they are. The model-judged numbers stay in `m23-heldout-answers.md`, tagged model-judged.
- If R1–R2 κ on `correct` (three classes) is below 0.6, the rubric is reported as unreliable, the adjudicated numbers are still published, and the README states the κ next to them.

## Variants

One analysis as written, plus one pre-specified sensitivity variant: `partial` counted as wrong. Both are reported. No other variant will be computed.

## Power

- κ: with prevalence of the minority class near 0.15 and true κ near 0.8, the 95% interval half-width is about ±0.17 at n = 100, ±0.12 at n = 200 and about ±0.11 for the census of 286.
- Wrong of returned, illustrated with the model-judged counts: with 1 wrong in 49 (rust), the Wilson interval is [0.4%, 10.7%]; with 7 in 152 (rmcp) it is [2.2%, 9.2%]. A census removes sampling error over these answers; the interval reflects only the size of the test split.
- A sample of 60 or 120 answers (Wilson upper bound 7.8% and 4.5% for a 2% miss rate) was considered and rejected by the owner in favour of the census.
- Reviewer time is estimated at 2 to 3 minutes per item, 10 to 14 hours per reviewer. This is an estimate, not a measurement.

## Secondary measurement: the verifier on raw owner labels

The README verifier number (κ 0.79 / 0.85) uses 100 owner labels after 24 were changed by the AI assistant, which could see the construction labels. The current verifier (`nli-deberta-v3-xsmall` with the M22 guard) has never been scored on the raw owner labels.

- Run once: `lumen-lab bakeoff --claims ../benchmarks/labels/claims-human.jsonl --name m22-verifier-human-raw`, with the build at the commit that follows this pre-registration and no change to the verifier.
- Report κ three-class and supported-vs-not with bootstrap intervals, n = 100, tagged human-labelled.
- The README shows the raw-label κ as the human number and the adjudicated κ beside it, tagged model-adjudicated, whatever the values.
- No variant; no threshold is changed after seeing the result.

## What could make the results wrong

- Two reviewers who share training or a view of the rubric can agree and still both be wrong; κ measures agreement, not truth.
- Reviewers see the reference answer when one exists, which may anchor them; the rubric tells them to judge against the corpus.
- Held answers are not reviewed, so coverage still depends on generated labels for held questions.
- The test split cases in the confirm and sealed tiers were read before; that does not bias the labels but means they cannot serve as an untouched hold-out.

## Deviations

- **2026-11-20, tier table.** The rmcp row of the data-tier paragraph was counted on split `rmcp-synth-300-g3`. The current frozen split is `rmcp-synth-300-g4`, under which the rmcp test cases are 87 dev, 57 confirm and 61 sealed; the sheet access is logged against g4. The rust row counted 86 test cases; 84 are scored (all tiered: 15 dev, 28 confirm, 41 sealed). Reason: g4 is the split every later read uses. Tiers change only the access log and the "burned" statement, not any label or measure.
- **2026-11-20, judge confusion matrix.** It covers the 256 answers that have a judge verdict, not all 286. `lumen-lab stage2` judges only questions with gold spans, so the 30 answers to questions labelled unanswerable have no verdict. Judging them now would be a new model run after registration.
- **2026-11-20, practice items.** The M23 runs hold only test rows, so the 5 practice items come from the dev rows of the two v1 runs.
- **2026-11-20, one labeller in both roles.** The owner named no second person and labels as both R1 and R2. Labels have not been collected yet. The R2 pass starts at least 7 days after the R1 pass ends. It uses the R2 order (seed 20261121) and a blank R2 file, and the R1 labels are not opened during it. The R1–R2 κ is reported as intra-rater (test–retest) agreement and never as inter-rater reliability. Every number from this audit is tagged "one labeller, self-agreement". Adjudication is done by the owner alone, with the source open, and is recorded as `self`. The κ < 0.6 decision rule still applies. Self-agreement overstates reliability, because memory of the first pass and a shared misreading both push it up. Inter-rater reliability stays unknown until a second person labels.
