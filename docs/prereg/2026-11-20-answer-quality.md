# Pre-registration: answer quality (risk-coverage, error gates, verifier on human claims, hosted rerun)

- Date: 2026-11-20
- Status: registered before the analysis code exists, before any risk-coverage number is computed and before any gate is applied to any row. The error categories in part B were read from dev-tier rows before this file was written; that reading is described in part B.
- Analysis code: `lumen-lab risk-coverage`, `lumen-lab error-gates`, `lumen-lab claim-sheets`, `lumen-lab claim-labels` (written and tested after this commit).
- Deviations: logged at the end of this file, dated, with the reason. Nothing above the deviations section changes after this commit.

## Data tiers

The answer runs are scored on `rust-synth-300` (split `rust-synth-300-g1`) and `rmcp-synth-300` (split `rmcp-synth-300-g4`). Every model-judged number in this file uses dev-tier cases only. The test-split cases in the confirm and sealed tiers were read before without a logged access and are burned for answer quality (`2026-11-20-blind-answer-audit.md`); they enter only the human analyses that the blind audit already registered, and are reported as burned test-split cases, never as a confirm or sealed result. Generating the claim sheet in part C is logged as one access per tier in `benchmarks/splits/*.reads.jsonl`.

## Label types

Every number carries one tag:

- **model-judged**: the stage-2 LLM judge (`groq/qwen/qwen3.8-27b`), with its "incorrect" verdicts replaced by the AI assistant's review in `benchmarks/labels/judge-audit.jsonl` where one exists. The review is model-made.
- **human-labelled**: adjudicated labels of two human reviewers (blind answer audit, or the claim sheet of part C).

## A. Coverage at fixed risk and the risk-coverage curve

**Question.** How much coverage does the M23 pipeline keep if its answer confidence is used as the only abstention threshold, at a fixed wrong-answer risk of 5% and of 10%?

**Rows.** The two M23 test runs, `rust-synth-stage2-m23-test` and `rmcp-synth-stage2-m23-test`.

**Candidates.** A row is a candidate when it has no error and a generated answer: `abstain_reason` is not `no_evidence` and the answer is not empty. Held rows that were held by the verifier or by calibration are candidates, because the run stores their generated answer and the judge graded it.

**Labels.** A candidate is wrong when its label is `incorrect`, or when the question is labelled unanswerable. Questions labelled unanswerable that `benchmarks/labels/unanswerable-audit.jsonl` marks answerable are left out of the population, as in the audited M23 table. A candidate to an answerable question without a verdict is left out and counted.

**Curve.** For every threshold t in the distinct candidate confidences, shown(t) is the candidates with confidence at least t.

- coverage(t) = answerable questions in shown(t) / answerable questions in the population (rows that are not candidates stay in the denominator);
- risk(t) = wrong in shown(t) / shown(t).

**Measures.** Per corpus:

- coverage at risk r, for r = 5% and 10%: the largest coverage(t) over thresholds with risk(t) at most r, with shown(t) at least 10; 0 when no threshold qualifies;
- the risk and coverage of the pipeline's own abstention (the shown rows), with Wilson intervals;
- the area under the risk-coverage curve (step function, coverage on the x axis).
- 95% intervals for coverage at risk and the area by a percentile bootstrap over cases (2,000 resamples, seed 7). Every rate is shown with its k/n.

**Variants.** Primary: `partial` counts as right. One sensitivity variant: `partial` counts as wrong. No other.

**Runs registered.**

1. Model-judged, dev tier (15 rust and 87 rmcp cases).
2. Human-labelled, when the blind answer audit is adjudicated: candidates are the 201 shown answers of the two M23 runs (all test-split tiers, burned), with the adjudicated `correct` field (`wrong` is wrong; an answer to a question labelled unanswerable is wrong unless adjudicated `correct` or `partial`). Held answers carry no human label, so this curve only runs from the current operating point down: its coverage can only fall. This is stated with the result.

No test, no correction: these are descriptive.

## B. Error analysis and at most three fixes

**What was read.** Before this file, the shown dev-tier rows of the two M23 test runs that the judge called incorrect or that answer a question labelled unanswerable were read with their questions, reference answers, judge reasons and assistant reviews (10 rows). After the review, 5 are wrong:

| Category | Count | Example |
| --- | --- | --- |
| Neighbouring item: the answer names an item next to the one asked about | 2 | `ToolCallContext` for the struct holding the MRTR state; `CallToolRequestMethod` for `CallToolRequestParams` |
| Wrong referent with the asked name kept | 1 | "`RequestState` extracts client responses" (that is `InputResponses`) |
| Nearby question: a related value from another context | 1 | the server's 1,000 ms poll default for the client's 500 ms fallback |
| Garbled generation | 1 | a sentence about module file paths that splices two passages |

Two more shown rust answers are to questions labelled unanswerable that the audit found answerable; one of them, "The reference does not specify what optimizations are allowed or disallowed …", is a non-answer shown as an answer. These categories are model-made (the assistant's reading), on 5 + 2 rows; they are a design input, not a result.

**Gates.** Two gates, applied to saved answers only (no generation, no LLM). Each turns a shown answer into an abstention.

- **G1, paraphrased refusal.** The pipeline treats an answer as a refusal only when it starts with the exact refusal sentence. G1 also abstains when the answer, lowercased, matches
  `\b(the )?(reference|references|documentation|documents|docs|context|sources?|passages?|text|evidence|corpus)( provided| given)? (does not|doesn't|do not|don't) (specify|say|state|mention|describe|provide|contain|include|explain|define|list)\b`
  or `\bnot (specified|mentioned|stated|described|provided|covered|defined) in the (reference|references|documentation|documents|docs|context|sources?|passages?|text|evidence|corpus)\b`
  or `\b(i )?cannot (answer|determine|find)\b`.
- **G2, hedged alternative.** Abstain when the answer contains a parenthetical that offers an alternative: the regex `\((or|alternatively|possibly|perhaps) ` (case-insensitive).

The neighbouring-item and nearby-question categories get no gate: no rule that reads only the question and the answer separates them from right answers on these rows, and a third gate would be fitted to one example.

**Design set.** The dev-tier rows of the two M23 test runs (the rows the categories came from). Results there are in-sample and optimistic, and are labelled so.

**Check set.** Dev-tier rows of `rust-synth-stage2-v2` and `rmcp-synth-stage2-v2` (train and dev splits, 53 rust and 112 rmcp dev-tier cases). These cases are disjoint from the design set, the answers come from an earlier pipeline version with the same generator, and their labels are the judge's verdicts without review (model-judged, unreviewed).

**Measures,** per gate and for G1 or G2 together, per set, corpora pooled and per corpus:

- shown answers the gate turns into abstentions, split into wrong and right (correct or partial);
- wrong of returned before and after, with Wilson intervals and k/n; coverage before and after;
- the paired difference in wrong of returned with a percentile bootstrap interval over cases (10,000 resamples, seed 7);
- exact McNemar p for "shown and wrong" and for "shown and right", Holm-adjusted over the family of the 2 gates × 2 outcomes on the check set, pooled. The design-set p values are shown unadjusted and are not tested.

**Decision rule.** A gate goes into the pipeline (Rust, `lumen-server`) only if, on the check set pooled, it removes no more right answers than wrong answers and removes right answers from at most 1% of the shown answers. Otherwise it is reported as a negative result and not implemented. With about 5 wrong answers in the design set and an unknown number in the check set, no gate is expected to reach significance; significance is not required for adoption, and a gate adopted on this rule is reported as unconfirmed until a fresh, untouched confirm tier exists.

## C. The verifier on at least 300 human-labelled claims

**Question.** How well do the verifier's per-sentence verdicts agree with human support labels on real answer sentences?

**Population.** Every answer sentence with at least one citation that resolves to a stored source, from generated answers (shown, or held by the verifier) on the test split of the four runs of the blind answer audit (`rust-synth-stage2-m23-test`, `rust-synth-stage2`, `rmcp-synth-stage2-m23-test`, `rmcp-synth-stage2`). Each sentence comes from the run's stored trace (sentence text, cited tags, verifier verdict); the trace is matched by question and answer text, and a row with no matching trace is skipped and counted.

**Sample.** Strata by the stored verifier verdict. All sentences the verifier called `partial` or `unsupported` are taken. Sentences it called `supported` are shuffled with seed 20261120 and taken until the sheet holds 400 items, or all of them if fewer. Sampling weights (stratum size / taken) are kept in the key.

**Sheet.** Two reviewers, R1 and R2, label every item independently, in two orders (seeds 20261120 and 20261121). An item shows the sentence with its citation markers removed and each cited passage with its document path. It does not show the question, the answer around it, the run, the verifier verdict or any score. The key is a separate file.

**Rubric.** `supported`: the cited passages, as shown, state everything the sentence says. `partial`: they state some of it and not the rest. `unsupported`: they state none of it, or contradict it. A sentence that says the sources do not answer is labelled on what it claims about the sources. `skip` with a note when the sentence is not a statement (a fragment, a heading); skips are counted and left out.

**Adjudication.** As in the blind answer audit: κ on raw labels first, then discussion, then a third person, else the stricter label (`unsupported` over `partial` over `supported`).

**Measures.** Human-labelled, on the adjudicated labels, n stated:

- primary: Cohen's κ between the stored verifier verdicts and the adjudicated labels, three classes and supported-vs-not, with a bootstrap interval (2,000 resamples, seed 7), on the sample and weighted to the population;
- precision and recall of the verifier's "not supported" (partial or unsupported) with Wilson intervals, per stratum and weighted;
- secondary: the current verifier re-scored on the same items with `lumen-lab bakeoff --claims <adjudicated claims file>`, premise = the cited passages joined in tag order. The pipeline checks a sentence against its cited passages, not a join, so this is reported as a bench number beside the stored verdicts;
- R1–R2 κ on raw labels with its interval. Below 0.6 the rubric is reported as unreliable and the numbers are still published.

No threshold is changed after the result. No test.

## D. Hosted-model rerun

Not run in this task: it needs keys and money. Prepared only: a dev-tier answer run with a hosted generator, judged by the same judge, so it can be compared with the M23 dev-tier rows by the part A and part B measures. The command, the key and the cost estimate are in `benchmarks/results/answer-quality-hosted-rerun.md`. Its numbers are model-judged and its rows are dev tier. A rerun on confirm or sealed cases needs its own pre-registration.

## What could make the results wrong

- The model-judged labels come from an LLM judge that sees only the reference; its "correct" verdicts were never reviewed, so wrong answers it called correct are invisible in parts A and B.
- Dev-tier samples are small (15 rust cases). Intervals will be wide, and coverage at 5% risk can jump between thresholds.
- Confidence is not the pipeline's only abstention path (the verifier and refusals also hold answers), so the curve describes a different abstention rule from the one shipped.
- The gates were written after reading the design-set errors; only the check set can show whether they hurt right answers, and it was answered by an earlier pipeline version.
- Claim sentences come from the trace text, which may differ in whitespace from the shown answer; the verifier verdicts are those stored at the time of the run, not the current verifier's.

## Deviations

- 2026-11-20, before any sheet was generated or any number computed. **Part C population moves from the test split to the dev tier.** The test-split cases of the four audit runs include sealed-tier cases of `rust-synth-300-g1` and `rmcp-synth-300-g4`; each sealed tier has been read once (the blind answer audit) and `tiers.MAX_SEALED_READS` is 2, so the claim sheet would spend the last sealed read of both splits on a label task. Human support labels on answer sentences are also the data a verifier would later be tuned on, which belongs in dev. New population: every sentence with at least one resolving citation, from distinct generated answers (shown, or held by the verifier) to dev-tier cases in all stage-2 runs of the two corpora (`python/runs/stage2/<corpus>-*.jsonl`), one row per distinct (case, answer) pair, first run in file-name order. A count of the run files before this entry gave 635 such sentences (stored verdicts: 332 supported, 96 partial, 207 unsupported), so the sheet holds all 303 non-supported sentences and 97 supported ones. Access is logged once per split on the dev tier. The stored verdicts come from several pipeline versions; the key keeps the run of each item so results can be split by run. Sampling, rubric, adjudication and measures are unchanged.
- 2026-11-21, after the first error-gates run and before any gate was implemented. **A gate that fires on no check-set answer is reported as "silent", not as passing.** Neither G1 nor G2 matched any shown answer in the check set (0 of 58), so the rule's two inequalities hold as 0 ≤ 0. The rule reads "only if", a necessary condition; a gate the check set never exercised has no held-out evidence for or against it, so it is not adopted and not ported. The gates, the check set and the rule's inequalities are unchanged.
- 2026-11-21, after the claim sheet was generated and before any label exists. **The claim population is 590 sentences, not 635, and the sheet holds 270 non-supported sentences, not 303.** The count in the entry above read the run files only. The sheet needs the cited passages, which only the stored trace holds, so each answer must match exactly one trace (same question, answer, generator, confidence and verdicts). 17 answers match none or several and 24 sentences cite no tag that resolves in their trace; both are left out and counted on the sheet's manifest. Population: rust 190 (118 supported, 19 partial, 53 unsupported), rmcp 400 (202, 62, 136). The sheet holds all 270 non-supported sentences and 130 supported ones drawn with seed 20261120, weight 320 / 130; 400 items, at least 300 as pre-registered. Sampling, rubric, adjudication and measures are unchanged.
