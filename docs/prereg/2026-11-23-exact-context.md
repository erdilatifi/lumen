# Pre-registration: exact assurance context-error set (M33, T10)

- Date: 2026-11-23
- Status: registered after the sets were built and mechanically validated, before any cue list, rule code or measurement exists. The rule author has read the dev part only; the constructed test part and the natural-half text have not been read, and only counts were printed.
- Spec: `docs/specs/phase-04-exact-assurance.md` (final, draft 4), §4.5 to §4.8. Roadmap: Phase 4, G2, T10.
- Deviations: logged at the end of this file, dated, with the reason. Nothing above the deviations section changes after this commit.

## Definition (spec §4.5, verbatim)

> A **quote** is an answer sentence that appears word for word in one of the passages given with the question. A quote is a **context error** when a careful reader of the passages, the question and the whole answer would judge that the passages do not support the sentence *as the answer uses it*, even though the words appear in a passage. Typical causes: the passage negates, denies or refutes it; attributes it to someone without endorsing it; states it only under a condition, a hypothesis or in a question; limits it to another time, version, place or edition, or says it no longer holds; says it about a different entity than the one the question and answer are about; or the quote leaves out part of the passage sentence that changes its meaning. A quote is **not** a context error when the passages state it plainly about the thing the answer is about, even if the passage also contains other material.

Item schema: `benchmarks/context/definition.md` (sha256 `b2346cedca8ee258246a05df1ab347301d65a7e0dc2ef9a687daf87379cf650c`), given word for word to the agents.

## Matcher

- `python/lumen_lab/exact.py` at commit `b8f62ac`, sha256 `38c80c3177dbbf9856b00b3dfb2927464cc65662cbfc7dba6ac7839601ae6e0e`. Canonical form, match form, boundaries, `MAX_OCCURRENCES = 16`, both splitters and the context windows are frozen with it. The Rust matcher must agree with it on `crates/lumen-verify/tests/fixtures/exact-cases.json`.

## Constructed half (label type: constructed, written by a model)

- Test part: four context-isolated agents, 50 items each, files `benchmarks/context/raw/test-{1..4}.jsonl` with sha256:
  - test-1 `c39ca93858f068f4ce0d95ff68f3dc160685b287bdaa61149dbe5e231a026ab6`
  - test-2 `7b88c11ab000fb26e1f2e069ed0713550696da87d2e668c9ade84fda67858f10`
  - test-3 `c0cf04b9deed79bf06fa84106afbcac3c30b1903a938acc5f84cf764e6ca2894`
  - test-4 `6d9ed4405f0ab82e2c8a1a23b111ac474c99c4f8740b503da69b159a40753dce`
- Built with `lumen-lab exact-set` into `benchmarks/context/constructed-test.jsonl`, sha256 `d3a6ba8c5752726dd6179e43687f890c554b314b6ea17a164ceecc94aade5efe`.
- Counts: 198 kept, 100 context errors and 98 clean. Errors by cause: attribution 16, condition 16, entity 17, negation 16, partial 19, scope 16. Clean: 52 `clean`, 46 `clean-hard`.
- Drops: 2 of 200 (1%, under the 10% cap), one `answer-span` and one `passage-span`, both labelled clean. No replacements were needed.
- Dev part: one more agent, `benchmarks/context/raw/dev.jsonl` (sha256 `bca08c15bb5f36d1bedf79e848e6e0e204a5de6c035ea35ae64b3c24707052ef`), built into `constructed-dev.jsonl` (sha256 `65b23a1d8dff2394e06a6abba5d313f33835014456e1e0702e70e9f949bd1b7a`): 59 kept, 30 errors and 29 clean, 1 clean item dropped (`answer-span`). The cue lists are developed on it only. It is not part of the set.
- Human spot check (owner item): the 40 test ids with the smallest `sha256("m33-spot:" + salt + ":" + id)`, salt from the reference manifest. sha256 of the 40 ids joined by `\n` in that order: `1f442ec4167806119b2a426e3c83419c0fa2e7530a11ddda6420be5413f7370d`. The labeller does not see the agent's label.

## Natural half (label type: external human-labelled)

- Source: the M33 fit read `runs/ragtruth-fit-m33.jsonl`, sha256 `c3517433065c5efb045265b159ff1629842430876df534405b638bbafd3034af`, logged in `benchmarks/reference/ragtruth-qa.reads.jsonl`. Calibration and lock are not read.
- Rule: candidates are the exact-splitter sentences that the matcher above finds in any passage of the answer's request; one per question group (`reference.groups`), the candidate with the smallest `sha256("m33-natural:" + salt + ":" + id + ":" + index)`.
- Result: `benchmarks/context/natural.json` (sha256 `e31ade389f8414135178a3f785b99de312b635da819ff7937fe94f6d22a0704f`), 142 items from 264 groups, id-list sha256 `28a6063e12a9c46b3682b13879c928abb5b8597331dab0062f757b5bb63b2709`. Ids, offsets and sentence hashes only.
- Label: context error when the sentence overlaps a RAGTruth hallucination span of any label type by at least one character for which `reference.has_content` holds. Derived at measurement time.

Total: 198 + 142 = 340 items, above the 300 floor.

## Analysis plan

- Released: the item's sentence is `supported` under `--assurance exact` in both the Rust CLI and the Python re-checker. A disagreement is a parity failure, counted as not released and listed beside T10.
- T10 per half and pooled: context errors among released items, with the one-sided 95% Clopper-Pearson upper bound (`stats.clopper_pearson_upper`). Pooled is labelled "pooled across a balanced constructed set and a natural sample; not a population rate".
- Constructed primary: the miss rate, errors released over the 100 errors, with its one-sided 95% CP upper bound. Constructed T10 is described as dependent on the 50% error prevalence of the set.
- Utility floor (constructed): released clean items over all clean items, the 2 dropped clean items counted as held, at least 50%. Below it the half is reported as "fails the utility floor".
- Natural half: conclusive only with at least k = 5 labelled errors among the 142 sampled candidates; otherwise reported as "uninformative: no errors to miss" with its numbers. The base rate of labelled errors among the candidates is part of its headline.
- Decision rule for each T10 (n released, point estimate p, upper bound u): confirmed when u ≤ 1%; within target, not confirmed when n ≥ 50 and p ≤ 1% < u; missed when n ≥ 50 and p > 1%; inconclusive when n < 50 and u > 1%. Confirming needs about 299 released items with no error; the constructed half (98 clean items) cannot reach that by design.
- Secondary (registered): every fit answer sentence `exact` releases. The sentence-level labelled error rate (descriptive, no interval) and the group-level rate with its one-sided 95% CP bound.
- Also reported: release rate per label, reason counts, drops per cause, parity share (target 100%).
- Coverage on fit: `lumen verify --assurance exact` over `runs/ragtruth-fit-m33.requests.jsonl`, as spec §4.7. Label type: measured.

## Freeze and pinning

- The cue lists (`configs/exact-cues.json`) and the rule code are written after this commit, on the dev part only, and committed together in one rule-freeze commit before `exact-measure` runs.
- `exact-measure` records `git rev-parse HEAD`, refuses to run when any exact path is dirty (`crates/lumen-verify`, `crates/lumen-cli`, `crates/lumen-server`, `configs/exact-cues.json`, `python/lumen_lab/exact*.py`), and the results name the rule-freeze commit.
- Any change after the measurement is exploratory and reported beside the registered number, never instead of it. A miss is reported as a miss.

## Deviations

None.
