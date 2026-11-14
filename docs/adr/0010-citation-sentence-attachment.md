# 0010. Citation tags belong to the sentence before them

Status: accepted (M1)

## Context

Generators write citations both ways: `It is dropped [S1].` and `It is dropped. [S1]`. Unicode sentence segmentation puts a tag that follows the full stop at the start of the next sentence, which made the first sentence look uncited (capped at `partial`) and gave the next one a citation it did not make.

## Decision

`verify::answer_sentences` segments the answer and then moves any run of leading `[Sn]` tags to the end of the previous sentence. While streaming, a sentence is not checked until the next sentence has real content, so a tag split across tokens (`[S`, `1]`) is never lost.

## Consequences

- Claim checks and the `citation` events agree with what a reader sees.
- A sentence that only consists of tags is merged into its predecessor.
