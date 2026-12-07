# Answer quality: error gates

- Date: 2026-11-21
- Commit: `535e821bbcb2d283446489e8098b0b9539c5e5b2` (working tree had changes)
- Seed: 7; tier: dev
- Pre-registration: `docs/prereg/2026-11-20-answer-quality.md`

Gates and the decision rule are fixed in the pre-registration. The design set is where the gates were read off; the check set is the only one the rule is applied to. Label type: model-judged.

## Design set (M23 dev-tier rows, in-sample, model-judged with review)

### rust-synth-stage2-m23-test

| Gates | Removed wrong | Removed right | Wrong of returned before | after | Paired difference [95%] | Coverage before | after | McNemar p wrong | McNemar p right | Holm p wrong | Holm p right | Rule |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| G1 | 0 | 0 | 1/4 = 25.0% [4.6, 69.9] | 1/4 = 25.0% [4.6, 69.9] | +0.00 pp [+0.00, +0.00] | 4/9 = 44.4% | 4/9 = 44.4% | 1 | 1 | - | - | silent |
| G2 | 0 | 0 | 1/4 = 25.0% [4.6, 69.9] | 1/4 = 25.0% [4.6, 69.9] | +0.00 pp [+0.00, +0.00] | 4/9 = 44.4% | 4/9 = 44.4% | 1 | 1 | - | - | silent |
| G1 or G2 | 0 | 0 | 1/4 = 25.0% [4.6, 69.9] | 1/4 = 25.0% [4.6, 69.9] | +0.00 pp [+0.00, +0.00] | 4/9 = 44.4% | 4/9 = 44.4% | 1 | 1 | - | - | silent |

Left out: {'labelled unanswerable, audited answerable': 4}.

### rmcp-synth-stage2-m23-test

| Gates | Removed wrong | Removed right | Wrong of returned before | after | Paired difference [95%] | Coverage before | after | McNemar p wrong | McNemar p right | Holm p wrong | Holm p right | Rule |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| G1 | 0 | 0 | 4/67 = 6.0% [2.3, 14.4] | 4/67 = 6.0% [2.3, 14.4] | +0.00 pp [+0.00, +0.00] | 67/87 = 77.0% | 67/87 = 77.0% | 1 | 1 | - | - | silent |
| G2 | 1 | 0 | 4/67 = 6.0% [2.3, 14.4] | 3/66 = 4.5% [1.6, 12.5] | -1.42 pp [-4.59, +0.00] | 67/87 = 77.0% | 66/87 = 75.9% | 1 | 1 | - | - | passes |
| G1 or G2 | 1 | 0 | 4/67 = 6.0% [2.3, 14.4] | 3/66 = 4.5% [1.6, 12.5] | -1.42 pp [-4.59, +0.00] | 67/87 = 77.0% | 66/87 = 75.9% | 1 | 1 | - | - | passes |

Left out: none.

### Pooled

| Gates | Removed wrong | Removed right | Wrong of returned before | after | Paired difference [95%] | Coverage before | after | McNemar p wrong | McNemar p right | Holm p wrong | Holm p right | Rule |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| G1 | 0 | 0 | 5/71 = 7.0% [3.0, 15.4] | 5/71 = 7.0% [3.0, 15.4] | +0.00 pp [+0.00, +0.00] | 71/96 = 74.0% | 71/96 = 74.0% | 1 | 1 | - | - | silent |
| G2 | 1 | 0 | 5/71 = 7.0% [3.0, 15.4] | 4/70 = 5.7% [2.2, 13.8] | -1.33 pp [-4.32, +0.00] | 71/96 = 74.0% | 70/96 = 72.9% | 1 | 1 | - | - | passes |
| G1 or G2 | 1 | 0 | 5/71 = 7.0% [3.0, 15.4] | 4/70 = 5.7% [2.2, 13.8] | -1.33 pp [-4.32, +0.00] | 71/96 = 74.0% | 70/96 = 72.9% | 1 | 1 | - | - | passes |

Answers the gates remove:

| Case | Gate | Label | Answer (first 160 characters) |
| --- | --- | --- | --- |
| `01a1da583ffa` | G2 | wrong | The struct name representing the client role is `RoleClient` [S6]. The parameters for calling a tool provided by an MCP server are represented by the `CallToolR |

## Check set (v2 dev-tier rows, model-judged without review)

### rust-synth-stage2-v2

| Gates | Removed wrong | Removed right | Wrong of returned before | after | Paired difference [95%] | Coverage before | after | McNemar p wrong | McNemar p right | Holm p wrong | Holm p right | Rule |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| G1 | 0 | 0 | 2/27 = 7.4% [2.1, 23.4] | 2/27 = 7.4% [2.1, 23.4] | +0.00 pp [+0.00, +0.00] | 27/53 = 50.9% | 27/53 = 50.9% | 1 | 1 | - | - | silent |
| G2 | 0 | 0 | 2/27 = 7.4% [2.1, 23.4] | 2/27 = 7.4% [2.1, 23.4] | +0.00 pp [+0.00, +0.00] | 27/53 = 50.9% | 27/53 = 50.9% | 1 | 1 | - | - | silent |
| G1 or G2 | 0 | 0 | 2/27 = 7.4% [2.1, 23.4] | 2/27 = 7.4% [2.1, 23.4] | +0.00 pp [+0.00, +0.00] | 27/53 = 50.9% | 27/53 = 50.9% | 1 | 1 | - | - | silent |

Left out: none.

### rmcp-synth-stage2-v2

| Gates | Removed wrong | Removed right | Wrong of returned before | after | Paired difference [95%] | Coverage before | after | McNemar p wrong | McNemar p right | Holm p wrong | Holm p right | Rule |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| G1 | 0 | 0 | 4/31 = 12.9% [5.1, 28.9] | 4/31 = 12.9% [5.1, 28.9] | +0.00 pp [+0.00, +0.00] | 31/112 = 27.7% | 31/112 = 27.7% | 1 | 1 | - | - | silent |
| G2 | 0 | 0 | 4/31 = 12.9% [5.1, 28.9] | 4/31 = 12.9% [5.1, 28.9] | +0.00 pp [+0.00, +0.00] | 31/112 = 27.7% | 31/112 = 27.7% | 1 | 1 | - | - | silent |
| G1 or G2 | 0 | 0 | 4/31 = 12.9% [5.1, 28.9] | 4/31 = 12.9% [5.1, 28.9] | +0.00 pp [+0.00, +0.00] | 31/112 = 27.7% | 31/112 = 27.7% | 1 | 1 | - | - | silent |

Left out: none.

### Pooled

| Gates | Removed wrong | Removed right | Wrong of returned before | after | Paired difference [95%] | Coverage before | after | McNemar p wrong | McNemar p right | Holm p wrong | Holm p right | Rule |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| G1 | 0 | 0 | 6/58 = 10.3% [4.8, 20.8] | 6/58 = 10.3% [4.8, 20.8] | +0.00 pp [+0.00, +0.00] | 58/165 = 35.2% | 58/165 = 35.2% | 1 | 1 | 1 | 1 | silent |
| G2 | 0 | 0 | 6/58 = 10.3% [4.8, 20.8] | 6/58 = 10.3% [4.8, 20.8] | +0.00 pp [+0.00, +0.00] | 58/165 = 35.2% | 58/165 = 35.2% | 1 | 1 | 1 | 1 | silent |
| G1 or G2 | 0 | 0 | 6/58 = 10.3% [4.8, 20.8] | 6/58 = 10.3% [4.8, 20.8] | +0.00 pp [+0.00, +0.00] | 58/165 = 35.2% | 58/165 = 35.2% | 1 | 1 | - | - | silent |

Decision rule on the check set, pooled: G1 silent, G2 silent.
The rule is a necessary condition. A gate that fires on no check-set answer is reported as silent: it meets the rule only vacuously, the check set says nothing about it, and it is not adopted.

Answers the gates remove:

| Case | Gate | Label | Answer (first 160 characters) |
| --- | --- | --- | --- |

## Note (2026-11-22)

These answers were graded on the full draft, not the shown text. In strict mode Lumen shows only the sentences the verifier marked supported, so the shown answer can be shorter than what was graded. M55 regraded the shown text with the same judge where the freeze allows it (`answer-quality-shown-regrade.md`): 14 shown M23 answers differ from their draft. 6 are rmcp dev-tier rows, and 5 of the 6 fall from correct to partial. The other 8 are confirm and sealed rows, which the evaluation freeze keeps unread; regrading them is an owner decision. The tables on this page are not recomputed. From 2026-11-22 the lab grades the shown text (`python/lumen_lab/shown.py`).
