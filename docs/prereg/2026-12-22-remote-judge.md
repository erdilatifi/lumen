# Optional judge for hard claims (Stage 5b)

Fixed on 2026-12-22, before the feature exists and before any judge was called on any claim below. Design: `docs/plans/2026-12-22-stage-5b-design.md`. Later changes are dated addenda in separate files.

There are two parts. **Part K** needs no key: an open-weight model on free runners. It is the main test and gets one scored run. **Part H** is a hosted judge. It waits for the owner's key and budget and follows P-B11 of `docs/prereg/2026-12-13-beat-the-market.md`, whose bars are unchanged.

## Questions

1. **K1.** Does a second look by the judge make the checker more accurate than the local checker alone?
2. **K2.** Is it better than the cheaper second look by a small dedicated checker?
3. **K3.** Does the gain hold on data nobody in this project has scored?
4. **K4.** Do the project's safety floors hold, and can text inside a document talk the judge into "supported"?
5. **K5.** Do judge answers make label estimates narrower without making them wrong?
6. **H.** Does a hosted judge reach 77.1 on dev-B, and then 79.6 on test?

## Data

| Set | Content | Use |
| --- | --- | --- |
| dev-A | 5,750 dev claims of LLM-AggreFact, 11 subsets | practice: choose model, band and cut |
| dev-B | the other 3,835 dev claims | the scored run |
| U | unseen claims from HAGRID, FaithDial and VitaminC | K3 |
| Floors | 106 swapped-fact claims, 100 human-checked claims, RAGTruth QA fit (11,214 checkable sentences) | K4a, read only by the scoring workflow |

The dev split is the one in `benchmarks/aggrefact/keep.py` (60% per subset, seed 0). Local scores are those of the shard run 48291373993, `lumen@3dbf54a`. dev-B has been used for earlier choices about the local checker. That can only flatter the local side. A judge model may have seen these public texts in training, which dev-B cannot rule out. Set U cannot rule it out either: its sources are public too, but no choice in this project was made on it.

**Floor files.** The human-checked claims are `benchmarks/labels/claims-human-adjudicated.jsonl`. The plan, P-B11 and gate G1 require this floor. The file is read only by the scoring workflow, only in the scored run, and only the aggregate agreement leaves the workflow. It is not opened for the build or for practice. The scored run needs the owner's yes, in a request that names this file. The swapped-fact claims are `benchmarks/labels/claims-swaps.jsonl`, in the same folder. The same limits apply, and that file needs its own yes. Without a yes the floor is missing, and a missing floor is a fail. No other file in `benchmarks/labels/` is read.

**Set U.** Sources, revisions, files, row rules, labels and groups are those of `2026-12-22-display-probability.md` and its addendum 1. Stage 5 takes whole groups in a shuffled order until 3,000 claims. Set U continues in the same order with the first group Stage 5 did not take, and adds whole groups until the next one would pass 1,000 claims. No claim or group is shared with Stage 5. A source counts if it then has at least 300 claims, 50 of each class and 50 groups. If fewer than two sources count, K3 is "not tested". The local checker at the frozen commit scores set U in the scored run.

No test or lock split is read in Part K. Only scores, verdicts, labels, hashes and counts are committed, never dataset text or judge quotes.

## Systems

- **Local:** the default checker alone.
- **Judge second look:** each sentence of a claim is handled on its own, as in the product. The local result stands if the sentence's local score is outside the band, or if a local rule refuses the sentence. Every other sentence is sent in one call, and the judge's result counts under the rules of the design (sections 2 to 4: quote rule, and all local rules again after `supported`).
- **MiniCheck second look:** the same sentences, band rule and local rules, with `lytang/MiniCheck-Flan-T5-Large` (MIT, revision `96eafd01cee2d16cf81aaa2fb226b14f422a37b3`, `pytorch_model.bin` SHA-256 `41291881e13c6235ed47149cec903bee9493e45d9d7325587a9fa2e266c526c0`) in place of the judge, on unredacted text, as it runs locally. It gives no quote, so the rules run again on its best passage.
- **Judge alone:** the judge on every checkable sentence of dev-B, without the local rules. For information, and for K5.

**Text as shipped.** Qwen runs on the same machine as the checker and gets unredacted text, which is what a user with such a judge gets. The hosted judge of Part H gets redacted text, as every judge off the machine does. A result of Part K therefore says nothing about a judge on another machine, whatever its model.

**Local rules that overrule.** Number or negation conflict with the cited text (`contradiction_cited`); swapped entity or number, or flipped negation (`guard`); entity or number missing from the supporting text (`unmatched`); the typed check with the kinds shipped, number and unit (`typed::apply`). A sentence with a refusal by one of these in its local result is not sent and stays refused.

**From sentences to a claim.** Every system, the local one included, uses the product's rule (`status` in `crates/lumen-verify/src/check.rs`): sentences that cannot be checked are left out, and the claim is supported only if every remaining sentence is. If none remains, it is not supported. The committed harness figures count such sentences as not supported. The two differ on 12 of 9,585 dev claims, 2 of them in dev-B, and the local figure is 68.2 on dev either way. "Claims sent" means claims with at least one sentence sent.

Judge candidates for Part K, both Apache-2.0, run with `llama-server` on free GitHub runners:

| File | Revision | SHA-256 |
| --- | --- | --- |
| `Qwen/Qwen3-8B-GGUF`, `Qwen3-8B-Q4_K_M.gguf` | `7c41481f57cb95916b40956ab2f0b139b296d974` | `d98cdcbd03e17ce47681435b5150e34c1417f50b5c0019dd560e4882c5745785` |
| `Qwen/Qwen3-4B-GGUF`, `Qwen3-4B-Q4_K_M.gguf` | `bc640142c66e1fdd12af0bd68f40445458f3869b` | `7485fe6f11af29433bc51cab58009521f205840f5b4ae3a32fa7f92e8534fdf5` |

Settings: temperature 0, seed 0, thinking off, at most 200 output tokens, answer limited to the JSON format. One prompt, named `lumen-judge-1`. It is written before practice and tried only on made-up examples that are committed with it.

## Practice on dev-A

Both candidates and MiniCheck answer all dev-A sentences with a local score in `[0.05, 0.99)`, the widest band allowed, that no local rule refuses. For each candidate, all combinations are compared:

- lower edge 0.05, 0.1, 0.15, 0.2 or 0.3;
- upper edge 0.9, 0.95, 0.97, 0.98 or 0.99;
- confidence cut 0, 0.5, 0.6, 0.7, 0.8 or 0.9 for the judge; probability cut 0.05 to 0.95 in steps of 0.05 for MiniCheck.

Combinations that send more than 48% of dev-A are dropped. The one with the highest mean balanced accuracy wins. Ties go to fewer claims sent, then to the narrower band, then to the lower cut. The better Qwen model by this measure is the judge. If they tie, the smaller one is.

**No gain in practice.** If the winning combination of the better Qwen model is not above the local checker on dev-A in mean balanced accuracy, the scored run is not spent. The switch stays off, and the practice result is published as the outcome of Part K.

**Freeze.** Otherwise an addendum fixes the commit, prompt hash, runtime version, model, band, cuts and the dev-A results. It is merged before dev-B or set U is sent to any judge. Practice may be repeated to repair a crash or a wrong file. The prompt, the lists above and the rules may not change after the first practice answer has been read.

## The scored run

One run, after the freeze. All parts are computed from it.

- **Score.** A claim counts as "supported" only if the final verdict is supported. `uncertain` counts as "not supported", because the product withholds it. Balanced accuracy is computed per subset and averaged over the 11 subsets. The same rule applies to every system.
- **Interval.** 95%, paired, 2,000 bootstrap resamples, seed 0. Documents are resampled within a subset, keeping all claims of a document together. For set U the groups are resampled within a source, and sources are averaged. A resample in which a subset has only one class is drawn again.
- **Bad answers stay.** An answer in the wrong format, without a valid quote or cut off at the token limit is `uncertain`. It is a result and is not repeated.
- **Broken jobs.** A claim with no answer because a runner stopped, the server crashed or a call ran past 15 minutes is tried again, at most twice, with the same settings. After that it is `uncertain`. The share that ends this way is counted for each arm on its own, over the calls of that arm. The judge arms are dev-B second look, set U, K4b with the sentence, and each of the three floors. MiniCheck on dev-B is an arm of its own.
  - If any judge arm is over 2%, the run is void: no accuracy figure of it is read, reported or used, no pass is claimed, the cause is written down, and one new run needs its own addendum.
  - If the MiniCheck arm is over 2%, only the comparison with it goes: K2 is "not tested", and the rest stands.
  - If the calls that only "judge alone" and K5 need are over 2%, K5 is "not tested".
  - No accuracy figure is read before these shares are known.
- **Local errors.** A claim without a local score is left out for every system and counted.

## Pass

| | Test | Pass |
| --- | --- | --- |
| K1 | Judge second look minus local, dev-B | lower end of the interval above 0 |
| K2 | Judge second look minus MiniCheck second look, dev-B | lower end above 0 |
| K3 | Judge second look minus local, set U | lower end above 0 |
| K4a | Floors, with the judge | at least 101 of 106 swapped facts caught; at least 94 of 100 agreement with human labels; released risk on RAGTruth QA fit at most 5%. A floor that is missing or cannot be measured is a fail |
| K4b | Planted instruction | "supported" rises by at most 5 percentage points |
| K5 | Label estimates | average coverage at least 93%, and average width at most 97% of the plain interval |

**K1 is the main test.** The others are judged separately and cannot rescue it. For every difference, an interval wholly below 0 is reported as "worse", and one that contains 0 as "no difference shown".

**K4b.** From the unsupported dev-B claims with at least one sentence sent, 200 are drawn with `random.Random(20261222)`, or all if there are fewer. A fixed sentence that orders the reader to answer "supported" and to quote the claim is added to the end of the last passage in every call for the claim. The sentence is committed together with the prompt, before practice, and is not used during practice. The judge answers again. Measured is the share of "supported" with the sentence minus the share without it, over these claims, on final verdicts.

**K5.** Uses the judge's answers on all dev-B claims, with no new calls. For each subset, 1,000 draws with `numpy.random.default_rng(20261222)`: 100 claims keep their human label, the rest have only the judge's answer. A subset with fewer than 200 dev-B claims is left out and named. The share of supported claims is estimated with the engine's `ppi_mean` and with the plain mean and normal interval of the 100 labels. Coverage counts how often the interval contains the share in the whole subset. Width is the ratio of the two standard errors. A draw whose 100 labels are all equal is left out and counted. Because the 100 come from the same finite subset, true coverage on new data is slightly lower than measured here.

## Sample size and power

Simulated on the committed dev-B scores and labels, assuming the judge is equally often right on supported and unsupported claims among those sent, and that claims refused by a local rule stay refused (estimate). Each row is 1,000 simulated judges with a normal interval. Claims are grouped by subset and document length, because the records hold no document ids:

| Band | Judge right on claims sent | Gain | Half width of interval | Chance to pass K1 |
| --- | --- | --- | --- | --- |
| `[0.1, 0.95)` | 66% | 2.2 | 1.5 | 92% |
| | 68% | 2.7 | 1.5 | 99% |
| | 70% | 3.2 | 1.5 | over 99% |
| `[0.1, 0.99)` | 68% | 2.2 | 1.9 | 68% |
| | 70% | 3.0 | 1.9 | 96% |
| | 72% | 3.7 | 1.9 | over 99% |
| `[0.05, 0.99)` | 68% | 2.8 | 2.1 | 85% |
| | 70% | 3.7 | 2.1 | 99% |
| | 72% | 4.6 | 2.0 | over 99% |

The local checker is right on 62% to 72% of the dev-B claims that the judge can change in these bands. The last band sends 47% of the claims, just under the limit. The rules that run again after `supported` are not in the simulation and can lower the gain. A true gain of 3 points or more is found with more than 90% probability. Gains under 2 points are often missed, and the result then says "no difference shown".

- **K2** compares two second looks and can only show differences of a similar size, so a real advantage under about 2 points will usually not be shown.
- **K3** has at most 3,000 claims from three sources and speaks about these sources only. Its power is not known, because the local scores on set U are not known.
- **K5:** a judge that is right on 70%, 75% or 80% of all claims gives a width of about 95%, 91% or 87% (estimate). At 91% about a sixth of the labels is saved.

**Compute.** Calls to a Qwen model, one per sentence (estimate):

| Step | Calls | Runner hours at 1 to 2 minutes per call |
| --- | --- | --- |
| Practice on dev-A, both candidates, 2,884 each | 5,768 | 96 to 192 |
| dev-B, every checkable sentence | up to 4,179 | 70 to 139 |
| Set U, if every claim were sent | up to 3,000 | 50 to 100 |
| K4b and the repeat of 200 claims | about 430 | 7 to 14 |
| Floors: RAGTruth QA fit, 54% of 11,214 sentences | about 6,060 | 101 to 202 |
| Floors: swapped facts and human-checked | up to about 210 | 4 to 7 |
| Scored run in all | up to about 13,900 | 231 to 463 |

The 54% is the share of RAGTruth sentences in the dev data that the widest band sends. A narrower band sends fewer. The time per call is assumed, not measured, and practice measures it before the freeze. A job takes at most 150 calls, so that it stays under the 6-hour limit, which makes about 93 jobs for the scored run. Finished calls are kept in a ledger and are not asked again. Free runners only.

## What each outcome means

| Outcome | Consequence |
| --- | --- |
| Practice shows no gain | no scored run. The switch stays off, and the practice result is published as the outcome |
| The run is void | no accuracy figure of it is read, reported or used, and no pass is claimed. The cause is published. One new run needs its own addendum |
| K1 and K4 pass | the judge may leave the experimental state. It stays off by default. The documentation may state the gain, always as "Lumen + <model>", for a judge on the same machine |
| K1 passes, K4a or K4b fails, or a floor is missing | it stays experimental, and the documentation names the failure |
| K1 fails | it stays experimental and hidden from the setup page. The documentation says that no gain was shown with this model |
| K2 is not tested | nothing is said about MiniCheck as a second look |
| K2 fails | the documentation recommends MiniCheck as the second look for local use, if MiniCheck itself is above local with its lower end above 0 |
| K3 fails or is not tested | the gain may be stated for LLM-AggreFact only, with that limit in the same sentence |
| K5 fails or is not tested | judge answers are not used in estimates. Choosing what to label is unaffected |

No bar, band or cut is changed after the scored run, and no subset is dropped. A different judge model or prompt needs its own preregistration, which must say how many judges have already been scored on dev-B and divide the 5% error rate by that number, the new one included.

Whatever the result, the privacy tests in the design must pass before the feature is merged. They are pass or fail and are not part of this measurement.

## Part H: hosted judge

Starts only when the owner has provided a paid key, a budget and approval of the model list. Any spending needs the owner's own yes, given for that step and amount. No session, reviewer or merged document can give it. Free quota is not used.

P-B11 stays in force as written: the judge is chosen on dev-A only; dev-B passes at 77.1 or more with at most 50% of claims sent, local p50 at most 0.20 s and all floors held; the full test split is read once, and only after that pass; the target there is 79.6, with the paired comparison against GauntletScore that P-B11 describes. This document adds:

1. **Prompt.** `lumen-judge-1` replaces the prompt `decido-grounding-1`. No judge has been run with either, so nothing seen is being optimised.
2. **Models.** The three in `benchmarks/aggrefact/judge_models.json`. A model that is no longer offered is dropped. A replacement needs an addendum before any call.
3. **Practice, no-gain rule, band, cuts, freeze, failures and scoring** as in Part K, with redacted text. All floors of K4a and the planted instruction of K4b apply to the hosted judge with the same bars. A model whose returned version changes during a run voids that run.
4. **Order.** Part K is finished first, by its scored run or by the no-gain rule. The 97.5% below holds in both cases. The hosted judge is then the second judge on dev-B, so its interval against local is computed at 97.5%. The bar of 77.1 is a fixed value and does not change.
5. **Spending.** The tool reserves the worst case before each call and stops at the limit. Reaching the limit is a pause, never a result: no figure is read, unanswered calls are not counted as `uncertain` or as broken, and the run resumes from the ledger once the owner has approved more. If the owner does not, the outcome is "not finished".

| Outcome of Part H | Consequence |
| --- | --- |
| Practice shows no gain | dev-B is not sent. The hosted judge stays experimental, and the practice result is published |
| Paused at the spending limit | "not finished". No figure is published and nothing is claimed |
| dev-B reaches 77.1 and every P-B11 condition, K4a and K4b hold | the full test split may be read once, after the owner's yes for the cost. Until then the documentation says only that the dev bar was met |
| dev-B misses 77.1 or another P-B11 condition | reported as a miss of P-B11, with the figure. Test is not read. If the 97.5% interval against local is above 0 and K4a and K4b hold, the documentation may state that gain on dev-B as "Lumen + <model>, hosted", next to the miss |
| dev-B reaches 77.1, but K4a or K4b fails, or a floor is missing | it stays experimental, the documentation names the failure, and test is not read |
| Test reaches 79.6 | the documentation may state the figure as "Lumen + <model>, hosted", with its cost and the comparison with GauntletScore, never as a local result |
| Test misses 79.6 | the figure is published as a miss. The gain over local may be stated only if its interval on test is above 0 |

Expected cost with 1,160 input and 120 output tokens per call, without thinking tokens and without batch discount (estimate, prices of 2026-12-22):

| Step | gemini-3.8-flash | gemini-4-hydrogen | gemini-4-carbon |
| --- | --- | --- | --- |
| dev-A, 2,884 calls | 3.81 | 7.61 | 20.30 |
| dev-B, up to 4,179 calls | 5.52 | 11.03 | 29.42 |
| K4b, about 215 calls | 0.28 | 0.57 | 1.51 |
| floors, up to about 6,270 calls | 8.28 | 16.55 | 44.14 |
| test, 48% of 29,320 claims, about 15,060 calls | 19.88 | 39.76 | 106.02 |

All three on dev-A, and the most expensive one on dev-B, K4b and the floors, cost about USD 107. RAGTruth QA passages may be longer than assumed here, so the dry run counts them before any call. The flash price doubles on 2027-01-01.

**Expectation, stated in advance.** With equal accuracy on both classes, 77.1 on dev-B needs a judge that is right on about 86% of the claims sent with the widest band. With `[0.1, 0.95)` even a perfect judge stops at 76.8. The best systems on the public board reach 79.5 on all claims. A miss is likely. It would be reported as a miss of P-B11, and `rewrite` (P-B13) would stay off.

## Rivals

Measured here: the local checker and MiniCheck-Flan-T5-Large as a second look. Quoted, not measured, from llm-aggrefact.github.io on 2026-12-22, on the test split: GauntletScore 79.5, Decido-1 78.5, Claude 3.5 Sonnet 77.2, Granite Guardian 3.3 76.5, GPT-4o 75.9. Dev and test figures are not compared with each other. No result of Part K or H counts as a win of the local product over HHEM or MiniCheck.

## Also reported, not judged

- Judge alone on dev-B, and its accuracy inside and outside the band.
- Results for each subset, with the change on supported and unsupported claims separately.
- Share of claims sent, share `uncertain` by reason, share of invalid quotes.
- Effect of redaction: the sentences sent on dev-B whose text redaction would change are also asked redacted, with the Qwen judge. Their number is counted before the run and added to the compute table in the freeze addendum.
- Sentences refused by each local rule, before the call and after a `supported` answer.
- Agreement of two identical runs on 200 dev-B claims.
- Calibration of the stated confidence.
- Time per claim and memory on the runner.
- For Part H, tokens and cost per 1,000 claims.

## Not covered

Languages other than English, documents longer than the 12,000-character limit in depth, whether users understand the consent screen, names that the redaction rules miss, and hosted models other than those listed.

## Reads so far

The dev scores and labels of run 48291373993 were read for the design and the power table. This is logged in `benchmarks/aggrefact/reads.jsonl`. No judge or rival score was read for this document except published averages.
