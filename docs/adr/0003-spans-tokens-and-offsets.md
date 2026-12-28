# 0003. Spans are Unicode code-point offsets; tokens are word and punctuation units

Status: accepted (M0)

## Context

Span-anchored evaluation (plan 5.1) needs one definition of "character" shared by Rust, Python and the browser, and one definition of "token" for budgets that does not depend on the embedder.

## Decision

- Every span, chunk boundary and evidence offset is a half-open range of Unicode code points into the normalised document text. Rust converts at the edges with `CharMap`; Python string indices already are code points; the web app slices with `Array.from(text)`.
- A budget token is a match of `\w+|[^\w\s]`. Chunk limits, packing budgets and recall@budget all use it, so a 2,000-token budget means the same thing for every chunker and embedder.
- Normalisation (`lumen_core::text::normalize`): CRLF becomes LF and invisible format characters are removed (soft hyphen, zero-width space and non-joiner, direction marks and overrides, word joiner and invisible operators, BOM, tag characters and the rest of U+E0000 to U+E0FFF); the zero-width joiner stays because it builds emoji. A variation selector stays only where it has a use: U+E0100 to U+E01EF directly after an ideograph, as in Japanese names, and one of U+FE00 to U+FE0F after a character that is not white space or an ASCII letter, as in emoji. A run of them can carry hidden text, so the rest of a run is removed. Two limits are known: one selector after any other character stays, even where it selects no form, and can carry about 4 hidden bits per character; and the flags of England, Scotland and Wales are built from tag characters, so they become a black flag. The search for instructions aimed at an assistant keeps no selector at all. HTML becomes Markdown-like text with `#` headings; Markdown and code are kept verbatim.
- No Unicode normalisation. NFC and NFD forms of the same text are different text; a change between them is an edit.
- `conformance/vectors.json` pins normalisation, slicing (with UTF-8 and UTF-16 offsets for each span), anchor capture and anchor re-anchoring on emoji, ZWJ sequences, combining marks, CRLF, NFC and NFD, tabs, zero-width characters and repeated text. The Rust core, the Python port (`lumen_lab.anchor`) and an independent JavaScript implementation (`conformance/anchor.mjs`) all run it in CI.

## Consequences

- Budget tokens are not model tokens. A 256-token chunk is roughly 300–350 WordPiece tokens, well inside bge-small's 512 limit.
- Gold spans survive chunker changes, and the browser can highlight evidence without a round trip.
- A client in a UTF-16 language (JavaScript, Java, C#) must convert: `String.length` and string indices count UTF-16 units, and an emoji outside the Basic Multilingual Plane is two of them. The vectors give both offsets for every span.
