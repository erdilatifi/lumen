# Related work

Many tools evaluate or build retrieval-augmented generation. This page says how Lumen's approach to ground truth differs, and where others got there first. Descriptions follow each project's public documentation; no dated record of that reading is kept, so treat them as a summary and send corrections.

## How the ground truth is stored

The main difference between retrieval evaluators is what counts as "the right evidence" for a question.

| Approach | Examples | What changes the score when the chunker changes |
| --- | --- | --- |
| Statements judged by an LLM | LLM judges: an LLM splits the expected answer into statements and decides which ones the retrieved context supports. | The judge's reading of each new chunk. Scores cost LLM calls and vary with the judge. |
| Reference context strings | String similarity between retrieved and reference contexts. | Reference texts written for one chunking may not match chunks cut another way. |
| Document or chunk ids | TREC and BEIR-style qrels, which judge whole documents or passages. | Chunk ids do not survive re-chunking; document ids are too coarse to tell which part was found. |
| Character or token spans in the source | Chroma's [chunking evaluation](https://www.trychroma.com/research/evaluating-chunking) scores token-level recall, precision and IoU against excerpts quoted from the corpus. Lumen stores gold evidence as character spans. | Only how much of the gold text the new chunks cover. |

Chroma's work showed that span-level ground truth makes chunkers comparable. Lumen builds on the same idea and adds:

- **Re-anchoring.** When a document changes, gold spans are moved to the new text and reported as exact, fuzzy or stale, so a test set survives edits to the corpus ([Concepts](concepts.md)).
- **Scoring at a token budget.** Recall is measured on what fits in the context the LLM would receive, with overlapping passages paying only for new text.
- **External results.** `lumen-lab score-external` scores ranked passages from any system, given as text or offsets, with paired bootstrap comparisons between runs ([Scoring retrieval](evaluation.md)).
- **One span model for evaluation and answers.** Citations in Lumen's own answers point at the same kind of span, with the document revision they were cut from.

## What Lumen does not claim

Many applications answer questions from documents with citations. Lumen does not claim citations, per-sentence checks, abstention or CI gates as new. Its differences are smaller and specific: citations are character spans tied to a document revision, each sentence is checked by a local NLI model while the answer streams, and abstention is calibrated on measured data with the coverage it costs stated ([Limits](limits.md)).

## When to use something else

- You need accounts, teams and permissions: use a RAG application built for that.
- You want to judge answer quality, tone or safety: use an evaluation platform with LLM judges.
- Your documents never change and your ground truth is already chunk ids: span anchoring adds little.
