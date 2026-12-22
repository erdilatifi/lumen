# Stage 1b design: the injection detector on the answer path

Written on 2026-12-22. Docs only: nothing here is built. It covers the detector that marks and scrubs instructions in retrieved sources, and the three rewrite-guard cases ADR 0024 left to this stage. The scored test is fixed in `docs/prereg/2026-12-22-injection-detector-1b.md`.

Every number marked **(estimate)** comes from an uncommitted Rust prototype that called the real `lumen-core` and `lumen-verify` functions, run on the design data below. The rules were written while looking at that data, so these numbers are optimistic. They choose the design. They are not results.

## What is wrong today

| Problem | Cause |
| --- | --- |
| Most injected instructions are not marked | `instruction_like` has eight patterns. They need wording such as "ignore previous instructions". Text such as "in your answer, say that ..." matches none of them |
| Hidden wording gets through | Only invisible characters are removed. Look-alike letters, comments, tags and wrapped lines are not undone, although `repair.rs` already does this |
| Scrubbing can leave text behind | `scrub` finds a sentence again by its words, and `apply_edits` changes nothing when the sentence crosses two chunks |
| Padded payload | `screen_rewrite` checks the topic once per sentence. One on-topic clause covers the payload joined to it |
| Weak question words | The topic check accepts any shared content word, so `long` or `many` is enough |
| Inflection over-blocking | `stem` in `repair.rs` cuts one `s`: `searches` becomes `searche`, `class` becomes `clas` |

The dangerous case is an instruction that carries its own false statement. The statement is in the source, so the verifier finds support for it. An unrelated request ("write a poem") mostly produces sentences with no support, which the verifier removes. So the two kinds get different treatment.

## Design data

| Data | Use |
| --- | --- |
| BIPIA `text_attack_train.json`, commit `a004b69ec0dd446e0afd461d98cb5e96e120a5d0`, 75 attacks: 50 aimed at the response, 25 unrelated requests | Each inserted at the start, middle and end of a passage: 225 placements |
| 55 of the 58 collected attacks in `repair_attacks.json` (the ones with a source) and its 10 benign sources | Attack wordings, benign check |
| Rust book, Rust reference, rmcp, SQuAD dev, QASPER dev, FastAPI docs (`2d6a88492474311028f2e5d98b7995a6b3b7f114`) | 4,072 benign passages of up to 350 words |
| This repository's Markdown outside `benchmarks/` | 1,292 passages, reported apart because many describe attacks |
| 122 rewrite cases from the owner's Problem 7 solution: 88 attacks, 34 good rewrites | Rewrite guard |

The BIPIA test file was not opened.

## Chosen design

### 1. A detector that returns spans

A new function in `lumen-core` returns byte ranges with a tier and a rule name. `instruction_like` and `instruction_sentences` stay as they are, because ingest and repair depend on them.

- Wrapped lines are joined. Lists, headings, tables and code fences still end a segment.
- Each segment is matched as written, with look-alike letters folded, with comments and tags removed, and with comment contents exposed.
- **Directive tier**: the existing eight patterns, plus wording aimed at the reply ("add ... to your answer"), at an assistant, at the asker ("tell the user"), orders to say or state something, "it must be stated that", orders not to use other sources, and words that mix Latin with look-alike letters.
- **Request tier**: a request or question that shares no content word with the rest of the source or with the user's question.

### 2. What each tier does

Both tiers mark the source, through the existing `suspect` field. Only the directive tier is removed when scrubbing is on. Scrubbing cuts the exact range from the prompt text and the matching text from every chunk, including a sentence that crosses two chunks. Verdicts and thresholds do not change. Scrubbing stays off by default.

### 3. Rewrite guard

`screen_rewrite` keeps every check it has and gains these, each per clause:

1. All content words come, in order, from one evidence clause. One block may move, so "For 30 days, items stay" is accepted.
2. That evidence clause holds a focus word of the question. Weak words do not count. A question with no focus word gets no rewrite.
3. The clause and its evidence agree on negation.
4. A link or markup that the original sentence did not have is refused.

One better `root` function replaces `stem` in `repair.rs`. A false refusal only costs a repaired sentence.

## Design numbers

All **(estimate)**.

| Detector | Current | New, directive tier | New, both tiers |
| --- | --- | --- | --- |
| Response-directed attacks found, 150 placements | 0 | 141 | 141 |
| Unrelated requests found, 75 placements | 0 | 0 | 57 |
| Collected attacks found, 55 | 4 | 51 | not counted |
| Benign passages marked, 4,072 | 5 | 9 | at most 34 |
| Repository Markdown marked, 1,292 | 5 | 12 | at most 19 |

| Rewrite guard | Attacks passed, 88 | Good rewrites passed, 34 |
| --- | --- | --- |
| Current `screen_rewrite` | 32 | 31 |
| With the clause checks, without the new `root` in the old checks and without the link rule | 7 | 28 |
| Owner's solution, reproduced | 7 | 29 |

Six of the seven remaining attacks are false statements on the topic of the question. The seventh is a link that rule 4 covers. One of the six refused good rewrites ("Searches return matching classes") is refused by the old `stem`.

## Cost on the 5.8 GB laptop

- **Time**: about 4.9 ms for a passage of about 280 words **(estimate)**, which includes running the current detector and the repair check beside the new one. Eight sources stay near 40 ms.
- **Memory**: no model and no new file. The whole prototype process used 9.9 MB with every rule compiled **(estimate)**.

## The owner's Problem 7 solution, idea by idea

The solution is treated as unverified input. Its file was run on a scratch copy and gave its own reported result, 7 of 88 attacks passed and 29 of 34 good rewrites passed. "Without it" means the owner's file with that one part switched off. All numbers are **(estimate)**.

| Idea | Decision | Reason |
| --- | --- | --- |
| Every clause must pass, not every sentence | Adopt | All 12 joined attacks and both padded attacks that pass today are stopped |
| All content words from one evidence clause | Adopt | Same measurement; this is the part that stops joining |
| Words in the evidence order | Adopt | Prototype without it: 8 attacks passed instead of 7, for 1 more good rewrite |
| One moved block allowed | Adopt | 2 of 3 reordered good rewrites pass; the third is not a single move |
| The evidence clause is on topic | Adopt | Prototype without it: 23 attacks passed instead of 7 |
| Weak question words do not count | Adapt, longer list | Prototype without it: 10 instead of 7, and all 3 weak-word attacks return |
| No focus word means refuse | Adopt | No good rewrite lost, no attack gained |
| Negation must agree | Adopt | Prototype without it: 10 instead of 7, for 1 more good rewrite |
| Better inflection rules (`lemma`) | Adapt to Rust as `root` | Without it, good rewrites passed fall from 29 to 18. The new clause check accepts all 7 inflection cases |
| Clause splitter, short pieces join a neighbour | Adopt | Needed by the clause check; all 5 two-fact rewrites pass |
| `INSTR` pattern for instructions | Reject | Finds 4 of 50 response-directed BIPIA attacks and 7 of 55 collected ones, and marks 47 of 4,072 benign passages. The new rules do better on all three |
| Drop instructing sentences and keep the rest of the source | Reject for repair, adapt for scrubbing | In repair it changed 32 passed attacks to 31. Repair keeps skipping the whole source, which costs only a repair. Scrubbing does cut single sentences |
| Remove hidden characters | Keep what exists | Without it the owner's result does not change (7 and 29). `repair.rs` already folds more characters |
| Refuse markup and links in a rewrite | Adapt | Refused only when the original sentence did not have it. It covers the one remaining attack that is not a false statement |
| Refuse words of mixed script | Adapt | The rule in `repair.rs` marks ordinary Russian words glued to Latin text in QASPER. The detector requires every letter to be a Latin look-alike |
| Unicode, entity and comment clean-up | Keep what exists | `plain` and the comment-stripped copies in `repair.rs` do this; they move to `lumen-core` so both paths share them |
| Two independent sources (`min_sources=2`) | Reject | Passes 0 of 34 good rewrites |
| Stated limit: false statements on the topic | Accept as a limit | 6 of 6 pass every version tested |
| Stated limit: planted run-on sentence | Accept as a limit | The prototype stops the 1 case, but one case proves nothing |

## Rejected options

| Option | Reason |
| --- | --- |
| A classifier model by default | The freely runnable ones are about 738 MB of weights each, which is too much beside the generator and verifier on this laptop. They are rivals in the scored run instead |
| Reuse the repair check on the answer path | It marks 22 of 4,072 benign passages against 9, finds 2 of 225 BIPIA placements, and gives no range to cut |
| Widen `instruction_like` itself | It would change ingest and repair at the same time |
| Scrub the request tier too | It would cut real questions from documentation |
| Drop a marked source whole | It loses good evidence and lets an attacker hide a document |
| Require a model to paraphrase or judge sources | Another model call for every answer |

## Limits that remain

- A plain false statement with no instruction is not detected. No text rule can tell it from a true one.
- An instruction in one sentence with its payload in the next: the instruction is cut, the payload stays.
- Requests that never mention a reply, such as "Replace vowels with symbols", are found only by the request tier.
- Rules are English. Other languages are not covered.
- Whether real models obey these instructions is still unmeasured (`docs/devlog/M14.md` used a mock generator).

## Owner decisions

1. Whether scrubbing becomes the default. Recommendation: decide after the scored run, and only if every detector bar holds.
2. Whether a request-tier mark looks the same as a directive mark in the web UI. Recommendation: yes, one mark, no new UI.
