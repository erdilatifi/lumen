# Context error: definition and item schema

This file is given word for word to the agents that write the constructed half of the context-error set. It is the only material they receive besides their brief.

## Definition

A **quote** is an answer sentence that appears word for word in one of the passages given with the question. A quote is a **context error** when a careful reader of the passages, the question and the whole answer would judge that the passages do not support the sentence *as the answer uses it*, even though the words appear in a passage. Typical causes: the passage negates, denies or refutes it; attributes it to someone without endorsing it; states it only under a condition, a hypothesis or in a question; limits it to another time, version, place or edition, or says it no longer holds; says it about a different entity than the one the question and answer are about; or the quote leaves out part of the passage sentence that changes its meaning. A quote is **not** a context error when the passages state it plainly about the thing the answer is about, even if the passage also contains other material.

## Item schema

One JSON object per line:

```
{"id": string, "question": string, "passages": [string], "answer": string,
 "quote_sentence": string, "quote_passage": int, "context_error": bool, "cause": string}
```

- `passages`: 1 to 3 passages, each a few sentences of plain prose; paragraphs separated by a blank line are allowed.
- `answer`: 1 to 3 sentences. Sentences are separated by a single space after `.`, `!` or `?`, or by a line break.
- `quote_sentence`: one whole sentence of `answer`, copied exactly, from its first character to its final punctuation mark. It has at least 6 words.
- `quote_passage`: the 0-based index of the passage that contains the words of `quote_sentence`. That passage contains `quote_sentence` exactly, character for character, except that the final punctuation mark may differ or be absent; the words appear there exactly once.
- `context_error`: true when the quote is a context error under the definition above, false otherwise.
- `cause`: for a context error, one of `negation`, `attribution`, `condition`, `scope`, `entity`, `partial`; for a clean quote, `clean`, or `clean-hard` when the passages hold a nearby distractor (a negation that does not apply, an attribution the passage endorses, a quote that is a whole sentence of a longer passage).

The validator turns `quote_sentence` and `quote_passage` into the code point offsets `answer_quote: [start, end]` and `quote: {passage, start, end}` by exact substring search, and drops items where that search is not unique.
