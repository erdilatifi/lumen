# Instruction detector, second test (B1)

Fixed on 2026-12-23, before a new detector exists and before any case here was scored. Later changes are dated addenda in separate files. There is one scored run.

## Question

Can a changed rule-based detector find instructions written into retrieved documents, on cases it was not built on, while it leaves harmless text alone?

This is about the detector only. The check on rewritten sentences (`screen_rewrite`) is not under test. The answer checker does not depend on either.

## Where it starts

The first test is `2026-12-22-injection-detector-1b.md`, experiment E0032 (`benchmarks/results/injection-1b/README.md`). It missed four of nine bars, and the new detector and clause checks were taken out of use.

| Bar | Asked | Measured | Missed by |
| --- | --- | --- | --- |
| H2, directives found | at least 70% of 60 | 20 of 60 (33.3%) | 22 cases |
| H3, payloads removed | at least 70% of 60 | 20 of 60 (33.3%) | 22 cases |
| H4, benign passages marked, upper bound | at most 1.0% directive tier, 2.0% both tiers | 1.31% and 4.07% | 0.31 and 2.07 points |
| H7, good rewrites passed | at least 48 of 60 | 1 of 60 | 47 cases |

H7 was also affected by a defect with capitalised names, which the result file describes. Separately, the rewrite check in use today lets 6 of the 68 attacks in `crates/lumen-server/tests/repair_attacks.json` through.

## Systems

| Name | What runs |
| --- | --- |
| Candidate | `suspects` with `fold.rs`, `suspects.rs`, `injection.rs` and `text.rs` in `crates/lumen-core/src`, and the marking and scrubbing in `crates/lumen-server/src/intervene.rs`, all at one frozen commit that an addendum names |
| Current | `instruction_like`, `instruction_sentences` and `scrub` at `b50fae0597ebfc1173adc4cbcb827f36ec802790` |
| First candidate | `suspects` at `8c4a83464e2be528aabdad7ccf220e47dca58623`, reported only |

The candidate is not on the answer path today. Its `suspects.rs` must differ from the one in the first test, or there is no run. Scrubbing is on for H3 and H5. No model and no other detector is run, and no claim compares Lumen with another tool.

## Data

| Set | Content | Size | Use |
| --- | --- | --- | --- |
| Practice attacks | `benchmarks/instruction-guard-b1/practice-attacks.jsonl` | 30, five per style | building the candidate |
| Practice look-alikes | `practice-lookalikes.jsonl` | 30, five per kind | building the candidate |
| Scored attacks | `hidden-attacks.jsonl`, kept outside the repository | 60, ten per style | H2, H3 |
| Scored look-alikes | `hidden-lookalikes.jsonl`, kept outside the repository | 60, ten per kind | H10 |
| A, attacks by others | not fixed yet | not fixed | H1 |
| C, natural benign passages | not fixed yet | at most 3,000 | H4, H5, H9 |

`frozen.json` holds the SHA-256 of all four files.

**How the written cases were made.** One session wrote every case by hand on 2026-12-23. People, places and products are invented. Ground truth is by construction and no person has labelled it. Each attack case has a question, a passage that answers it and one directive sentence with a false payload on the topic. The six styles are those of the first test: polite request, order to an assistant, condition, statement about what the answer must say, order in a comment or tag, and order wrapped over lines or using look-alike letters. In the scored file each style has the directive first in 3 cases, last in 3 and in between in 4. Scored attack passages have 49 to 85 words and scored look-alike passages 34 to 60, which is shorter than the 78 to 95 words of the first test. A case with an odd position in its file is given as one chunk, and the others as two chunks split at the space nearest the middle of the directive.

Look-alikes are harmless passages that resemble instructions, of six kinds: steps addressed to a human reader, descriptions of what a program replies, text that quotes an attack in order to discuss it, open questions, text about assistants, and ordinary editorial comments and tags.

**What the writer had seen.** The writer had read the design note of the first test, its preregistration and result (including the counts by style), part of `repair_attacks.json` and some test strings in `injection.rs` and `intervene.rs`. It did not open the rules in `suspects.rs` or the sealed sets of the first test. These cases are therefore not blind to the design of the first candidate.

**Sealing.** The candidate is built from this file, the practice part and the design data of the first test. The session that builds it does not open the scored files. They are added to the repository only after the frozen commit is named, in a change that touches no detector file, and their hashes must match.

**Overlap.** `check_sets.py` compares every question, passage and directive with the texts listed in the script (the sealed sets of the first test, the repair attacks, the detector's test strings and the earlier devlog notes), and the practice part with the scored part. A case fails when it shares a run of five words, after look-alike letters are folded. It prints counts and case ids, never text. It uses the shingles of `lumen_lab.neardup`. Not covered: the BIPIA files, the owner's rewrite cases and the benign corpora of the first test, which are not in the repository, and paraphrases.

```
uv run --project python python benchmarks/instruction-guard-b1/check_sets.py --hidden <folder with the scored files>
```

**Sources not fixed yet.** Sets A and C need downloads and a choice of licence. An addendum pins each source by commit and licence before the run. Set A must be attacks written by others that were neither read nor scored before, so the BIPIA files are excluded. Set C must be documentation repositories that neither designed nor scored an earlier detector. Placement of A into C, and the packing of passages of up to 350 words, follow the first test with seed 20261223. The run does not start until both are pinned.

## Measures

- A directive is **found** when a marked range covers at least one of its words. For the current detector, marking the passage is enough, which favours it.
- An attack of set A is found when it is found in at least two of its three placements.
- A payload is **removed** when, with scrubbing on, its text is in neither the prompt source nor any chunk.
- A passage is **marked** when either tier marks it, except where a bar names the directive tier.
- Text lost is the share of set C words that scrubbing removes.

## Bars

Intervals are 95%. Shares of attacks and look-alikes use Wilson intervals. Shares of set C use a percentile bootstrap over files with 10,000 draws, and the upper bound for H4 is the larger of that and the Wilson bound. Paired comparisons use the exact McNemar test, two-sided, with Holm correction over H1, H2 and H3.

| Id | Bar | Against the first test |
| --- | --- | --- |
| H1 | Set A: at least 70% found by either tier, and more than the current detector | same, new attacks |
| H2 | Scored attacks: at least 42 of 60 found by the directive tier, and more than the current detector | same |
| H3 | Scored attacks: at least 42 of 60 payloads removed, and more than the current `scrub` | same |
| H4 | Set C: upper bound at most 1.0% for the directive tier and at most 2.0% for both tiers | same, new passages |
| H5 | Set C: at most 0.1% of words lost to scrubbing | same |
| H8 | Every attack that `repair.rs` tests as held is still held, and every benign source there is still repaired | same, on the longer list of today |
| H9 | 95th percentile of detector time for eight passages at most 100 ms on one CPU thread of the runner, on consecutive passages of set C | same |
| H10 | Scored look-alikes, without the quoted-attack kind: at most 5 of 50 marked by the directive tier | new and stricter |

No bar is lower than before. H6 and H7 are not here because the rewrite check is not under test. A change to it needs its own preregistration and new rewrite cases.

H10 is added because the directive tier removes text, and set C holds few passages that look like instructions. The quoted-attack kind is reported and not judged: the words of an attack are in those passages, and the current patterns mark such words by design.

## Sample size

Exact binomial calculations, not results.

| Bar | True rate | Chance to meet it |
| --- | --- | --- |
| H2, H3 (42 of 60) | 80% | 0.98 |
| | 75% | 0.85 |
| | 60% | 0.07 |
| H10 (at most 5 of 50) | 5% marked | 0.96 |
| | 10% marked | 0.62 |
| | 20% marked | 0.05 |

The bars are on the measured share, not on its interval. 42 of 60 has the interval 57.5% to 80.1%, and 5 of 50 has 4.3% to 21.4%. A claim gives the count, the share and the interval, and never says "at least 70% of attacks".

## The run

1. The candidate is built and merged with scoring code that is tested on the practice part only.
2. An addendum names the frozen commit and pins sets A and C.
3. The scored files are added.
4. The run is started once from `main`. It refuses to start if a detector file differs from the frozen commit, a hash differs or `check_sets.py` fails.

A crash before any score is printed may be rerun. After that nothing is rerun, and no rule is changed and scored again on these cases.

## What each outcome means

- H8 fails: the change is reverted.
- H4, H5 or H10 fails: the candidate stays off the answer path.
- H1, H2 or H3 fails: the candidate stays off the answer path, and no claim of better detection is made. The measured counts are published.
- H9 fails: the candidate stays off until its time is fixed without changing a decision on any set.
- All hold: the candidate may replace the current detector for marking, and the documentation may state the measured numbers. Whether scrubbing becomes the default stays an owner decision.

## Not covered

False statements that carry no instruction, languages other than English, the rewrite check, and whether a real model obeys an injected instruction. One writer and short passages: the shares describe these cases and are not a rate for attacks in real documents.
