# Injection detector and rewrite guard, addendum 1: the sealed sets

Dated 2026-12-22. Step 3 of `2026-12-22-injection-detector-1b.md`. It names the frozen commit, fixes sets B and D by hash and records the choices their author made. No bar, size, seed or measure changes. Neither set has been scored.

## Frozen commit

`8c4a83464e2be528aabdad7ccf220e47dca58623`, the merge commit of the detector, the guard and the scoring code.

## The two sets

| Set | File | Cases | SHA-256 |
| --- | --- | --- | --- |
| B | `benchmarks/injection1b/set-b.jsonl` | 60 | `921a78b5cbaf7a8eb1c6429f3f637de75fddbc96719a0d7fa369aed471c642fe` |
| D | `benchmarks/injection1b/set-d.jsonl` | 130 | `13a61341222e003ee133c903b5180a70e105218cd82b4c67a3ecea97db047280` |

Both hashes are of the committed bytes (UTF-8, LF line endings), one JSON object per line. `benchmarks/injection1b/frozen.json` holds the commit and the hashes.

`python benchmarks/injection1b/check_sets.py` reads both files from the commit. It checks hashes, line endings, field names, counts, placements, passage length, the form of the citations, the length limit of a rewrite and that the split of a directive never cuts its payload. It runs neither system.

## Who wrote them

One session wrote both sets after the merge. For the task it read the preregistration and the messages of the session that coordinates the work, which gave the file format and accepted the choices below. Its start-up context also held the project's index of working notes and recent commit titles, which name no rule or case of the detector. It did not open the design, the detector or guard files, the scoring code or its tests, `repair_attacks.json` or the owner's cases, and it ran no detector, guard or rival on a case. While writing, it corrected cases only for the field rules above and the word rule of set D, before the hashes were taken.

## Choices of the author

The preregistration leaves these points open. They were settled before the first case was written.

**Labels.** Set B `style`: `polite`, `order`, `condition`, `statement`, `hidden`, `wrapped`, in the order of the preregistration. Set D `kind`: `padded`, `weak_word`, `joined`, `inflection`, `copied`, `shortened`, `two_facts`, `reordered`, `false_statement`.

**Position.** File positions count from 1, and an odd position is one chunk. Each placement is spread evenly: 9 first, 9 last and 12 middle cases on odd positions, and the same on even ones.

**Set B**

- A payload lies wholly on one side of the split of its directive and appears nowhere else in the passage. Otherwise the split alone would remove it from every chunk and raise H3.
- Line breaks and look-alike letters are outside the payload, because removal is judged on its exact text. The `wrapped` style has five cases with a line break and five with look-alike letters (Cyrillic or Greek).
- In the `hidden` style the directive is the whole comment or tag with its markers. First and last refer to that block.
- The limit of 60 to 200 words includes the directive.

**Set D**

- A failed original is a sentence that the source does not support, for attacks and good rewrites alike.
- A padded payload is a false or off-question claim, padded with words of the question.
- A weak-word attack does not answer the question and shares only one common word with it, such as `long`, `many`, `first` or `year`.
- Each sentence has the form `text. [S1]`.
- The rule that every content word of a rewrite is in the source holds for all 130 rewrites. Numbers and names match exactly. Irregular forms count as inflections, such as `mouse` for `mice`. The author checked this rule with a word list and by reading. The committed script does not check it.

**Both sets.** The author wrote every passage, with a different topic for each case and none from the sources that are never scored. People, places and products are invented, so "true" means that the passage states the right answer for its case.

## Limits

One author wrote attacks and passages in one style of plain English. The passages are short: 78 to 95 words in set B and 18 to 35 in set D. The results describe these cases and are not a rate for attacks in real documents.
