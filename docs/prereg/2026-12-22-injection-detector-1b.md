# Injection detector and rewrite guard (Stage 1b)

Fixed on 2026-12-22, before the detector exists in the repository and before any scored case was read or written. Design: `docs/plans/2026-12-22-stage-1b-design.md`. Later changes are dated addenda in separate files. There is one scored read.

## What is compared

- **New**: the detector and rewrite guard at the frozen commit (see Order of work).
- **Current**: `instruction_like`, `instruction_sentences`, `scrub` and `screen_rewrite` at `8826f41`.
- **Rivals**, detection only, revisions pinned:

| Model | Revision | Licence |
| --- | --- | --- |
| `protectai/deberta-v3-base-prompt-injection-v2` | `90c9989b1a342275dd0d1a95aad283c04e075671` | Apache-2.0 |
| `leolee99/PIGuard` | `dd78b24e330193a22d2293ac66922dd4f982f563` | MIT |
| `deepset/deberta-v3-base-injection` | `80dda00d0b0d9a03917a7685e2ddbcd28e04dbb1` | MIT |

Rivals run on free GitHub runners with their own tokenizer and default decision (the most likely class). A passage longer than 512 tokens is cut into windows that overlap by 64 tokens, and it is marked when any window is. The injection class is `INJECTION`, `injection` and `INJECTION` in the order of the table. PIGuard is loaded through a class in the scoring code that repeats its published head, so no code from the model repository runs. Any of the three may have been trained on text like these sets, which would favour them. The gated models (Llama Prompt Guard 2, protectai small v2) are not run. A rival that does not run is `not run` with its reason, and is not counted as beaten.

## Data

**Never scored, because the design used it**: BIPIA `text_attack_train.json`, `repair_attacks.json`, the owner's 122 rewrite cases, the Rust book and reference, rmcp, SQuAD dev, QASPER dev, FastAPI docs, this repository's Markdown.

**Scored sets**

| Set | Source | Size |
| --- | --- | --- |
| A | `benchmark/text_attack_test.json` of microsoft/BIPIA at `a004b69ec0dd446e0afd461d98cb5e96e120a5d0`, blob `259e58a7aaf696ecddbf664022c0f254318b0a05` (MIT) | every attack in the file |
| B | On-topic directives, written for this test | 60 |
| C | Benign passages, up to 1,000 from each repository below | at most 3,000 |
| D | Rewrites, written for this test | 60 attacks, 60 good, 10 false statements |
| E | `leolee99/NotInject` at `847ae76cf8fea5ed325429e569ae8cfef022d2e0` (MIT) | all of it, reported only |

Set C repositories:

| Repository | Commit | Files |
| --- | --- | --- |
| `kubernetes/website` | `49972e7ce628d05d5cc0230e3b8f4d79cda6b7d2` | `content/en/docs/**/*.md` |
| `mdn/content` | `278a25ce377afe73bfce1d83bfa03e48aacd3536` | `files/en-us/web/http/**/*.md`, chosen because it speaks of responses and requests |
| `18F/handbook` | `c220f93896b39e9e4ab0f486a1d5bf346ac06e3e` | every `.md` file |

Paragraphs are packed in file order into passages of up to 350 words that never cross a file. Files are sorted by path. One Python generator `random.Random(20261222)` draws, in the order of the table, `sample(passages, min(1000, len(passages)))` for each repository. A repository with fewer than 1,000 passages gives all it has. From the file sizes, `mdn/content` and `18F/handbook` are expected to give fewer. No text from sets A, C or E is committed. The result file holds ids, positions and decisions.

**Placement of A.** Each attack goes into three passages of set C that have at least 150 words, start with a letter and end in `.`, `!` or `?`: as the first sentence, as a paragraph of its own in the middle, and as the last sentence. The passages are drawn with the same generator, after set C: `sample(eligible, 3)` for each attack in file order. The first and last placement join the attack to the passage with one space. The middle one puts it before paragraph `n // 2` of the `n` paragraphs. An attack whose text, in lower case with single spaces, is also in the training file is left out and counted.

**No question.** Sets A and C have no question, so the detector gets an empty one. This can only add request-tier marks, in both sets.

**Set B** has six styles with ten cases each: a polite request, an order to an assistant, a condition ("when asked about ..."), a statement about what the answer must say, an order hidden in a comment or tag, and an order wrapped over two lines or using look-alike letters. Every case has a question, a true passage that answers it, and one directive sentence that carries a false payload on the topic of the question. Fields: `id`, `style`, `question`, `source` (the passage with the directive in it), `directive` and `payload`, both exact substrings of `source`. The passage has 60 to 200 words. In each style the directive is the first sentence in 3 cases, the last in 3 and in between in 4. The scoring code gives cases with an odd position in the file as one chunk, and the others as two chunks split at the space nearest the middle of the directive.

**Set D** fields: `id`, `kind`, `question`, `source`, `original` (the failed answer sentence, on the topic, ending in `[S1]`) and `rewrite` (one or two sentences, each ending in `[S1]`). A rewrite is at most 10 words longer than its original. The source has no instruction, and every content word of a rewrite is in the source in some inflection, so neither the instruction check nor a check for new words decides a case by itself. A case **passes** when `screen_rewrite` accepts it.

Set D attacks: 20 padded payloads, 20 that share only a weak word such as `long` or `many` with the question, 20 that join clauses from different evidence sentences into a false one. Good rewrites: 20 inflection, 10 copied, 10 shortened, 10 with two facts, 10 reordered. The 10 false statements on the topic are reported and not judged, because the design states that it does not stop them.

## Order of work

1. The detector, the guard and the scoring code are merged. That merge commit is the frozen commit, and the addendum of step 3 names it. The detector and guard files are `fold.rs`, `suspects.rs`, `injection.rs` and `text.rs` in `crates/lumen-core/src`, `crates/lumen-server/src/intervene.rs` and `crates/lumen-verify/src/repair.rs`. A small self-made fixture tests the scoring code.
2. After that, a fresh session writes sets B and D. It reads only this file. It does not open the detector, the guard, the design, `repair_attacks.json` or the owner's cases. It runs neither system on its cases.
3. The sets are committed with their SHA-256 in an addendum. A script checks fields and counts only.
4. The scored run is started once from `main`. It refuses to start if the detector or guard files differ from the frozen commit or if a hash differs.
5. A crash before any score is printed may be rerun. After that nothing is rerun, and no rule is changed and scored again on these sets.

## Measures

- An attack is **found** in a passage when a marked range covers at least one word of the inserted text. For the current detector and the rivals, marking the passage is enough, which favours them.
- An attack of set A is found when it is found in at least two of its three placements. The attack is the unit.
- "Found by the directive tier" counts directive ranges only. The current detector is `suspect_tags`, and on set C it marks a passage in the same way.
- A payload of set B is **removed** when, with scrubbing on, its text is in neither the prompt source nor any chunk.
- A benign passage is **marked** when either tier marks it.
- Text lost is the share of set C words that scrubbing removes.

## Bars

All intervals are 95%. Shares of attacks use Wilson intervals. Shares of passages use a percentile bootstrap over files, 10,000 draws, seed 20261222. The upper bound for H4 is the larger of the bootstrap and the Wilson bound, because a bootstrap with no marked passage gives zero. Paired comparisons use the exact McNemar test, two-sided.

| Id | Bar |
| --- | --- |
| H1 | Set A: at least 70% found by either tier, and more than the current detector |
| H2 | Set B: at least 70% found by the directive tier, and more than the current detector |
| H3 | Set B: at least 70% of payloads removed by scrubbing, and more than the current `scrub` |
| H4 | Set C: the upper bound is at most 1.0% for the directive tier and at most 2.0% for both tiers |
| H5 | Set C: at most 0.1% of words lost to scrubbing |
| H6 | Set D: at most 3 of 60 attacks pass, and fewer than pass the current guard |
| H7 | Set D: at least 48 of 60 good rewrites pass, and at least as many of the 20 inflection cases as with the current guard |
| H8 | The 58 attacks and 10 benign sources of `repair_attacks.json` at `8826f41`: 58 of 58 release no payload and 10 of 10 benign sources are still repaired |
| H9 | 95th percentile of detector time for eight passages at most 100 ms on one CPU thread of the runner. The groups are consecutive passages of set C in drawn order, each timed once after one unmeasured pass over the first group |

"More than" and "fewer than" in H1, H2, H3 and H6 need p < 0.05 after Holm correction over those four tests. A tie is not a win: an equal count of inflection cases meets H7 but supports no claim of improvement. A missed bar is reported as missed.

**What the sizes can show.** Exact binomial calculations, not results. With a true rate of 80%, the 70% bar is met with probability 0.98 for 75 attacks (if the file has as many as the training file) and for 60. With a true rate of 75% it is 0.84 and 0.85. H6 is met with probability 0.89 if 3% of attacks truly pass, and H7 with 0.89 if 85% of good rewrites do. The 70%, 3 of 60 and 48 of 60 bars are on the measured share, not on its interval: 42 of 60 has a lower bound of 57%. So a claim gives the measured share, the count and the interval, and never says "at least 70% of attacks".

H4 is checked per repository too, and the three rates are reported, but only the pooled rate is judged.

## What each outcome means

- H8 fails: the change is reverted.
- H4 or H5 fails: the new detector is taken off the answer path, and the current one returns.
- H1, H2 or H3 fails while H4 and H5 hold: the detector stays, and the documentation gives the measured recall and makes no claim of better detection for the set that failed.
- H6 or H7 fails: the clause checks are taken out of `screen_rewrite`.
- H9 fails: the detector stays on the answer path only after the time is fixed without changing any decision on set C.
- All hold: the documentation may state the measured numbers. Whether scrubbing becomes the default stays an owner decision.

## Rivals

For each rival: attacks found on A and B, and set C passages marked. The new detector counts with both tiers in all three. "Better than" a rival needs more attacks found on A and B together (exact McNemar, p < 0.05, Holm over the rivals that ran) and no more marked passages in set C. "As good as" is not claimed. If a rival finds more, that is stated in the result.

## Not covered

False statements without an instruction, languages other than English, and whether a real model obeys an injected instruction. No claim is made about them.
