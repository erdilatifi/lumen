# Answer quality: M23 answers regraded on the shown text

- Date: 2026-12-07
- Commit: `b1824286259911e222c4365c8871d52abee48829` (working tree had changes)
- Seed: 7; tier: dev
- Pre-registration: `docs/prereg/2026-11-20-answer-quality.md`

- Judge: `groq/qwen/qwen3.8-27b`, the judge of the M23 runs, with the M23 prompt. Label type: model-judged.

The M23 runs were graded on the full draft. With strict verification the reader saw only the supported sentences. Rows where every sentence was supported show the draft unchanged, and abstained or failed rows show no answer, so only shown rows with at least one sentence that is not `supported` can grade differently. Those rows are rebuilt from the stored trace with the rule of `verified_text` and graded again.

| Run | Shown rows that differ from the draft | Regraded (dev tier) | Not regraded (test split outside dev) |
| --- | --- | --- | --- |
| rust-synth-stage2-m23-test | 3 | 0 | 3 |
| rmcp-synth-stage2-m23-test | 11 | 6 | 5 |

## Verdicts, draft against shown text

| Run | Case | Draft verdict | Shown verdict | Sentences dropped |
| --- | --- | --- | --- | --- |
| rmcp-synth-stage2-m23-test | `01a1da583f4b` | correct | correct | 1 |
| rmcp-synth-stage2-m23-test | `01a1da583fb4` | correct | partial | 1 |
| rmcp-synth-stage2-m23-test | `01a1da583fe3` | correct | partial | 1 |
| rmcp-synth-stage2-m23-test | `01a1da583fef` | correct | partial | 1 |
| rmcp-synth-stage2-m23-test | `01a1da584004` | correct | partial | 1 |
| rmcp-synth-stage2-m23-test | `01a1da584007` | correct | partial | 1 |

Changed verdicts: 5 of 6.

Rows outside the dev tier are test-split rows of the confirm and sealed tiers. Regrading them sends held-out questions and reference answers to the judge, which the evaluation freeze forbids; lifting it is an owner decision. The same command with `--tiers dev confirm sealed --candidate ID --milestone ID` then regrades them in one step.
