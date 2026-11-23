# Phase 5 spec review: Goldfish passes

Each pass gave the current draft of `phase-05-better-signals.md` to a reviewer that saw only the spec and the repository, never this conversation. The reviewer scored the draft from 0 to 10 and wrote each finding as issue, why, scenario and change. The spec was revised after each pass. Pass 3 was the last allowed pass; draft 4 is final.

| Pass | Draft reviewed | Score |
| --- | --- | --- |
| 1 | 1 | 5 |
| 2 | 2 | 5 |
| 3 | 3 | 5 |

## Pass 1

| # | Issue | Resolution in draft 2 |
| --- | --- | --- |
| 1 | The swap set was built by the same author and logic as the guards, so T1 could be met by construction; paraphrased swaps were promised but not built. | `swapset.py` has its own extractors and shares no code with `typed.rs`; its hash is committed first. Paraphrase swaps are an owner item, and the gap 1 claim is narrowed. System (a) is reported per construction beside (b) through a `legacy` row in `verify-bench`, not a runtime flag. |
| 2 | Numbers without units and bare years would fire on unrelated values in real answers. | Unit-less numbers compare only when they share a following-noun head; a bare year counts only after a listed preposition or month or at clause end. A gated bound: typed guards fire on at most 2% of human-supported fit-sample sentences, every fire listed. |
| 3 | R and the substitution flag were judged together, r* was a maximum and the kill rule had no test. | (c1) flag and (c2) R judged separately; r* is the 95th percentile of dev controls; kill rule is an exact one-sided sign test p < 0.05 plus a false-reject rise of at most 1 point, with the detectable gain stated. |
| 4 | The default rule could pick a backend users cannot fetch, and compared many backends without correction. | Eligible-by-source backends are named; exported clean winners are recorded as "wins pending publication"; the gain bound is Bonferroni-adjusted over k backends. |
| 5 | Truncation could cut the claim; MiniCheck input form and training-data source were unclear; an AlignScore claim was unsupported. | Only the premise is cut, with a test over 512 tokens; MiniCheck uses `pair`; training data is copied verbatim from the pinned card; the AlignScore claim is gone. |
| 6 | int8 quantisation of large models could change rankings unseen; parity on 20 pairs was too weak. | fp32 when it fits under 3.5 GB, else int8, reported as a column; one fp32-versus-int8 AUROC measurement; parity is Spearman ≥ 0.99 over 200 dev pairs with the mean difference reported. |
| 7 | The 100 human claims were used as a ranking although they already tuned the margin. | They are an exploratory sanity check with intervals and rank nothing; a `benchmark_tuned` flag marks cards tuned on LLM-AggreFact. |
| 8 | Guards could be tuned after the bake-off saw fit data. | Guards are frozen and checked before the bake-off reads the fit sample; the bake-off runs once and later fixes are exploratory. |
| 9 | Check-set targets were pooled per guard, without intervals or power. | Targets per value kind (≥ 95% fire and hold), at least 20 test items per kind and expectation, two-sided Clopper-Pearson intervals, one read; shared model family stated. |
| 10 | T1 pooled across constructions with no uncertainty and an unpaired false-reject rule. | Per-construction rates with document-cluster bootstrap; headline is the unweighted mean; false-reject rule is paired with an upper bound of 2 points; two-sided `clopper_pearson` added to `stats.py`. |
| 11 | Thresholds and margin were hard-coded for every non-lexical backend; the multilingual backend would be blocked by the English gate. | `backend.json` carries thresholds and margin, read by `thresholds` and `margin::for_backend`; the language gate stays and mDeBERTa is scored in English only; a non-English set is an owner item. |
| 12 | The typed guard's input was unclear and could add model calls. | `typed::check` reads `check.evidence` as already chosen; a test checks the `Recorder` pair set is unchanged; the paraphrase limit of the 60% overlap is stated. |
| 13 | Combiner optimiser, lexical source, sample size, ties and budget prefixes were unspecified. | Numpy projected gradient with fixed settings; `l` from a `--backend lexical` run; whole groups up to 200 answers; tie rules for AUROC and AURC; prefix backends compared on the same prefix only; combiner labelled exploratory. |
| 14 | Acceptance did not bound regressions or cost of the shipped default. | Quality gate passes without re-baseline; changed fixture verdicts are counted; a new default stays within 2.0 GB and 4× xsmall p50. |

## Pass 2

| # | Issue | Resolution in draft 3 |
| --- | --- | --- |
| 1 | T1 was nearly met by the Phase 4 path: `unmatched` already turns an absent value into `partial`, which counted as a catch. | A catch is now `contradicted` or `unsupported`; number and name swaps draw their new value from the premise context when one exists (`rival_in_premise`, reported as its own row); T1 also needs a sign-test gain over (a). |
| 2 | The T1 false-reject rule allowed only a tie and disagreed with the residual kill rule. | One registered no-rise rule everywhere: at most 1 point at the point and 2 points at the paired upper bound. |
| 3 | r* at the 95th percentile of supported controls made (c2) fail by construction. | r* is the 99th percentile, an expected cost of about 1 point; power under the ceiling is stated. |
| 4 | Entity and identifier guards compared any name with any name. | Identifiers and entities must share a slot (same nearest content word); an entity fires only with exactly one unmatched entity on each side; an edge case shows the remaining risk. |
| 5 | Matched and rival were undefined across several evidence spans. | Matched is judged against the union of spans; a rival comes from any span; a test covers a value matched in a second span. |
| 6 | Coarser versions, hedges, scale words, ordinals and ambiguous unit letters would fire falsely. | Version prefix matches; hedged numbers are not compared; scale words multiply; ordinals have unit `none`; single-letter units dropped; the agents' holding definition names coarser and hedged values. |
| 7 | Widening `NUMBER_WORDS` changed steps 1–3, so `legacy` rows were not the Phase 4 path. | `typed.rs` has its own tables; steps 1–3 are untouched; a test checks eval-gate fixture verdicts under steps 1–3 are unchanged. |
| 8 | Check-set halves shared templates, the 95% target was a point under a wide interval, and agents could write paraphrase fires the rule refuses by design. | Items carry a `group`; the split hashes agent and group; the target is stated as a point with the bound shown; agents are told firing cases keep the sentence. |
| 9 | Contamination flags were set by judgement after export, not registered. | Flags and card hashes are frozen in a prereg addendum before any bake-off score. |
| 10 | The Bonferroni k counted backends that can never become default; some acceptance criteria were vacuous. | k counts only backends eligible by source and result; the minimum detectable gain is stated beforehand and no change is the expected outcome; criteria 5 and 7 reworded. |
| 11 | The 2% false-fire bound had no remedy without retuning on the fit sample. | Registered action: disable guard kinds by most false fires until the point is ≤ 2%; no rule edits from `fired.jsonl`. |
| 12 | Export memory and DeBERTa export fidelity were underestimated. | A free-memory pre-check of 3× the fp32 weights; parity on 200 non-RAGTruth pairs; int8 only after fp32 parity and at Spearman ≥ 0.98. |
| 13 | `thresholds` lives in `claims.rs`; partial sentences were treated unclearly. | File reference fixed; the guard acts on `Entailed` and `Partial` status; a test turns a `partial` sentence with a rival into `contradicted`. |

## Pass 3

| # | Issue | Resolution in draft 4 |
| --- | --- | --- |
| 1 | In-context swaps are matched through the union of spans, so no system can catch them, and the pooled catch target was out of reach. | In-context items are a separate row outside the pooled rates, registered as expected misses that measure the limit. |
| 2 | Almost every acceptance criterion could be met by reporting a miss, and the disabling action could turn every kind off. | A kind ships only if it passes its check set and the 2% bound; at least two kinds, one of them number or unit, must ship or the guards are reported as failed; a T1 miss limits what the docs may claim. |
| 3 | A 3× free-memory gate made the large exports unreachable on 5.8 GB. | The gate is 2.5×, calibrated on the first large export's measured peak; the prereg states beforehand that the 435 M models are expected to land on the owner list. |
| 4 | The default rule was nearly predetermined, with mDeBERTa eligible but certain to fail latency. | mDeBERTa is reported only; k is expected to be 1; the minimum detectable gain is computed from the actual group count before any other backend is scored. |
| 5 | Agents chose group names, so near-duplicate templates could cross the split, and firing cases covered only the easy regime. | Near-copies are clustered across agents by masked-stem Jaccard ≥ 0.6 and split by cluster; each agent writes 10 reworded firing items per file, reported apart as exploratory. |
| 6 | A 95% point target on about 42 items had a high false-fail rate, and holding was trivially met by a silent guard. | Fire and hold are judged separately on Clopper-Pearson lower bounds ≥ 80%, with pass probabilities for true 95% and 85% rates stated. |
| 7 | r* at the 99th percentile of about 90 dev controls was effectively a maximum, with its cost on the no-rise boundary. | r* is the 99.5th percentile of a quota-free dev control pool (`swapset --pool`), with a bootstrap interval; expected cost about half a point. |
| 8 | The sign tests treated swaps as independent while intervals clustered by document. | Both sign tests are document-level: one win, loss or tie per source document; the lower power is stated. |
| 9 | Month and year converted to days, so true restatements could fire. | Month and year convert to nothing and compare only within the same unit; a holding test covers `1 year` against `12 months`. |
| 10 | Dates and versions had no slot check, and the entity kind was the most fire-prone. | The slot rule covers dates and versions too; the entity kind is registered as likely to ship off. |
| 11 | The `legacy` row needed a hidden bypass, and `thresholds` and `margin` could not read a backend record. | `Checker.typed` is a library-only field set by `bench.rs`; both functions take `(id, Option<&BackendRecord>)`. |
| 12 | Premise-only truncation broke byte-identical registry ids, and an over-long claim had no fallback. | Registry ids keep longest-first truncation; backend directories fall back to it when under 32 premise tokens remain; a test covers a claim over 512 tokens. |
| 13 | Typed behaviour on `Quoted` sentences and the residual's evidence were undefined. | Typed skips `Quoted`, with a test; the residual uses the single best span only. |
| 14 | The combiner's guard weight would be fitted on a few dozen fires. | The guard is a fixed override (fired sentences get p = 0 and are left out of the fit); fires per fold are reported. |
| 15 | §3 said `windows` were always added. | Corrected: windows are tried only when no single sentence covers the claim. |
