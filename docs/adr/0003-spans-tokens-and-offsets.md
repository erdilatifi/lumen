# 0003. Spans are Unicode code-point offsets; tokens are word and punctuation units

Status: accepted (M0)

## Context

Span-anchored evaluation (plan 5.1) needs one definition of "character" shared by Rust, Python and the browser, and one definition of "token" for budgets that does not depend on the embedder.

## Decision

- Every span, chunk boundary and evidence offset is a half-open range of Unicode code points into the normalised document text. Rust converts at the edges with `CharMap`; Python string indices already are code points; the web app slices with `Array.from(text)`.
- A budget token is a match of `\w+|[^\w\s]`. Chunk limits, packing budgets and recall@budget all use it, so a 2,000-token budget means the same thing for every chunker and embedder.
- Normalisation: CRLF becomes LF; HTML becomes Markdown-like text with `#` headings; Markdown and code are kept verbatim.

## Consequences

- Budget tokens are not model tokens. A 256-token chunk is roughly 300–350 WordPiece tokens, well inside bge-small's 512 limit.
- Gold spans survive chunker changes, and the browser can highlight evidence without a round trip.
