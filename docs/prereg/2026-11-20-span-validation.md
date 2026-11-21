# Pre-registration: human validation of generated questions and gold spans

- Date: 2026-11-20
- Status: registered before any reviewer sheet was generated and before any human label exists.
- Analysis code: `lumen-lab span-sheets` and `lumen-lab span-analyse`, written and tested on synthetic inputs before labels are returned.
- Deviations: logged at the end of this file, dated, with the reason. Nothing above the deviations section changes after this commit.

## Why

Every retrieval number on the synthetic eval sets (claims 1 and 2 in `docs/claims-ledger.md`, and every stage-1 and chunking result built on them) is scored against gold spans that an LLM or a template wrote together with the question, from one passage. Two things can make such a gold span wrong as a target:

1. the span does not contain the answer (cut off, a signature without its doc line, the wrong half of a multi-hop pair);
2. the question is underspecified, or another place in the corpus answers it too, so a system that retrieves that other place is scored as a miss.

No person has measured either rate. The only prior check is `benchmarks/review/synthetic-spot-check.md` (M2): an automated pre-review of a 10% sample per set, with the verdicts then applied by the AI assistant that ran M2 (`docs/devlog/M2.md`, Test-set review). On rmcp it proposed accepting 18 of 30 sampled cases as they were, fixing the span on 6, changing the kind on 2, rejecting 3 and leaving 1 to the owner. It is prior context for this study, **not labels**: it was model-made, not blind, and several of its fixes were applied to the sets this study samples from.

## Questions

1. **Answer containment.** On each eval set, what share of answerable questions have gold spans that, read on their own, contain the answer to the question as asked?
2. **Ambiguity.** On each eval set, what share of answerable questions are underspecified or answerable from a place in the corpus other than their gold spans?
3. Do the two rates differ by case kind (factual, paraphrased, multi-hop)? Descriptive only; no test.

## Population

Answerable cases only (at least one gold span), not stale, not marked `rejected`, read from `.lumen/lumen.db` opened read-only. Unanswerable questions have no span to validate and are out of scope.

| Eval set | Part of the set | Factual | Paraphrased | Multi-hop | Answerable |
| --- | --- | --- | --- | --- | --- |
| `rust-template-300` (Rust Book and Reference, template questions) | `train` and `dev` splits | 219 | 0 | 0 | 219 |
| `rust-synth-300` (Rust Book and Reference, LLM questions) | dev tier of `benchmarks/splits/rust-synth-300-g1.json` | 30 | 24 | 8 | 62 |
| `rmcp-synth-300` (rmcp, LLM questions) | dev tier of `benchmarks/splits/rmcp-synth-300-g4.json` | 83 | 66 | 50 | 199 |

`rust-template-300` has no frozen tier split; its `test` split is left out so the questions any held-out run scores on stay unread by reviewers. For the two synthetic sets only the dev tier is read; confirm and sealed tiers are not opened. Generating the sheets is logged as one dev-tier access per split in `benchmarks/splits/*.reads.jsonl`.

All 1,141 gold spans of the three sets matched their stored anchor text in the document text at registration time, so the sheets show each span from the stored offsets.

## Sample

- 50 cases per eval set, 150 in all, drawn without replacement with `numpy.random.default_rng(7)`.
- Stratified by case kind within each set, proportional allocation, largest remainder: `rust-template-300` 50 factual; `rust-synth-300` 24 factual, 19 paraphrased, 7 multi-hop; `rmcp-synth-300` 21 factual, 17 paraphrased, 12 multi-hop. Within a stratum cases are ordered by id and the seeded permutation picks the first k.
- 5 practice items are drawn with the same generator from the answerable cases of the three populations that were not sampled. They are labelled by both reviewers before the main sheet and not analysed.
- Per-set rates are reported unweighted. Proportional allocation makes each sampled case stand for nearly the same number of population cases within a set (the largest difference in weight is one rounding step per stratum).

## Reviewers and blinding

- Two people, R1 and R2, label every item independently. Neither is the AI assistant; the owner names them. The owner may be one of them.
- Item ids are numbered by a permutation with seed 7; R1 sees that order, R2 the order of a permutation with seed 8.
- A sheet item shows: the question; for each gold span the document path, the span text, and the span in about 400 characters of context either side with the span marked. It does not show the eval set, the kind, the generator, the generated reference answer, the review status or the split. The document path shows which corpus an item comes from; that cannot be hidden.
- The key that maps item to eval set, case id, kind and review status lives in `key.json`. Reviewers do not open it, `benchmarks/review/`, `docs/devlog/M2.md` or the eval-set exports until both label files are complete, and do not discuss items before then.
- Reviewers may open the source corpus (pinned revision in the sheet header) and search it.

## Rubric

Two fields per item and an optional note.

**contains** (`yes`, `partly`, `no`): do the gold spans, as shown, state the answer to the question as asked?

- `yes`: the spans state the whole answer.
- `partly`: they state part of it: one of two things asked, an answer that runs past the edge of the span, or one of two multi-hop spans missing the piece it should give.
- `no`: they do not state the answer, or state a different item's.

**ambiguous** (`no`, `possibly`, `yes`): could a careful reader take the question to ask about something else, or is it answered as well by another place in the corpus?

- `no`: the question picks out one thing and the gold location is the place that answers it.
- `possibly`: it can be read two ways, or another passage probably answers it but you did not confirm one.
- `yes`: several items fit the question, or you found another passage that answers it as well or differently. Give that path in the note.

## Adjudication

1. κ is computed on the raw labels of R1 and R2 first, before any discussion.
2. Each disagreement is discussed by R1 and R2 with the source open; the agreed label, who decided (`discussion` or `third`) and a one-line reason are recorded. Raw labels are kept.
3. If they cannot agree and no third person is available, the stricter label stands (`no` over `partly` over `yes` for contains; `yes` over `possibly` over `no` for ambiguous), recorded as `stricter`, and the item is listed as unresolved.

## Measures

All intervals 95%. Every proportion is shown as k/n with its denominator.

- **Answer-containment rate (primary)**, per eval set: adjudicated `contains = yes` over sampled items, Wilson interval. `yes` or `partly` reported beside it.
- **Ambiguity rate (primary)**, per eval set: adjudicated `ambiguous = yes` over sampled items, Wilson interval. `yes` or `possibly` reported beside it.
- Both rates per eval set and kind, Wilson intervals; strata of fewer than 10 items are shown but not interpreted.
- **Agreement**: Cohen's κ between R1 and R2 on raw labels per field, three classes and worst class vs rest (`no` vs not for contains, `yes` vs not for ambiguous), bootstrap interval (2,000 resamples, seed 7), and raw percent agreement.

## Decision rules

- The containment and ambiguity rates of `rust-synth-300` and `rmcp-synth-300` are added to claims 1 and 2 of the claims ledger, whatever they are, tagged human-labelled.
- A set's gold is called **weak** when its adjudicated containment point estimate is below 90% or its ambiguity point estimate is above 10%. A claim that rests on a weak set keeps its number but the README states the rate next to it.
- If R1–R2 κ on either field (three classes) is below 0.6, that field's rubric is reported as unreliable; the adjudicated rates are still published with the κ next to them.
- No eval set is edited from these labels inside this study. Fixing spans is a separate, later change that will freeze a new split generation.

## Variants

One analysis as written, plus one sensitivity variant: `partly` counted as not containing and `possibly` counted as ambiguous (the "yes or partly" and "yes or possibly" columns above are this variant). No other variant will be computed.

## Power

- At n = 50 per set a Wilson interval around 85% runs from about 73% to 93% (±10 points); around 10% from about 4% to 21%. Per-kind strata are smaller and wider.
- κ: with a minority class near 0.15 and true κ near 0.8, the interval half-width is about ±0.13 at n = 150.
- Reviewer time is estimated at 1 to 2 minutes per item, about 3 to 5 hours per reviewer. This is an estimate, not a measurement.

## What could make the results wrong

- κ measures agreement, not truth; two reviewers can share a misreading.
- The ambiguity field depends on how hard a reviewer searches the corpus; "another place answers it" can be missed, so the ambiguity rate is a lower bound on what a full search would find.
- Showing context around the span helps judge where the answer ends but may lead a reviewer to credit text outside the span; the rubric asks about the span only.
- The samples are dev-tier and `train`/`dev`-split cases. Confirm, sealed and `test` cases were built the same way but are not read, so the rates carry over to them only by that construction argument.
- M2 already fixed some spans and rejected some cases in these sets, so the rates describe the sets as they are now, not the raw generator output.

## Deviations

- **2026-11-20, before any sheet was generated: one labeller in both roles, if no second person is named.** The owner has named no second reviewer for the two other human studies and labels both roles there (deviations of the same date in `2026-11-20-blind-answer-audit.md` and `2026-11-20-real-edit-reanchoring.md`). If that holds here too, the same rules apply: the R2 pass starts at least 7 days after the R1 pass ends, uses the R2 order (seed 8) and a blank `labels-r2.csv`, and the R1 labels are not opened during it. κ is then reported as intra-rater (test–retest) agreement, never as inter-rater reliability, and every number is tagged "one labeller, self-agreement". Disagreements are resolved by the owner alone with the source open and recorded as `self`. `lumen-lab span-analyse --one-labeller` writes the report that way. The κ < 0.6 rule still applies. Self-agreement overstates reliability; inter-rater reliability stays unknown until a second person labels.
- **2026-11-21, one labeller in both roles, confirmed.** The owner named no second person and labels as both R1 and R2 ("Me twice, log it"). No labels have been collected yet, and the sheets generated at c8042fb are unchanged. The conditional deviation above now applies in full. The R2 pass starts at least 7 days after the R1 pass ends, in the R2 order (seed 8), from a blank `labels-r2.csv`, and the R1 labels are not opened during it. κ is reported as intra-rater (test-retest) agreement and never as inter-rater reliability. Every number is tagged "one labeller, self-agreement", and the analysis runs with `lumen-lab span-analyse --one-labeller`. The owner adjudicates disagreements alone with the source open, recorded as `self`. The κ < 0.6 rule still applies. Self-agreement overstates reliability: inter-rater reliability stays unknown until a second person labels.
