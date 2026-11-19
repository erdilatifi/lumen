# M21 HTML cleaner on the rust book chapters

Corpus: the 55 rust book chapters that hold a gold span of a rust dev question (rust-synth-300 and rust-learner-60, dev tier, 85 questions with gold spans). Built by `lumen-lab htmlclean`; raw rows in `benchmarks/htmlclean/m21-htmlclean.json`.

Each chapter's Markdown is rendered to HTML and wrapped in synthetic mdBook-style page chrome: head style and script, a hidden cookie banner, a sidebar table of contents with all 55 chapters, a `role="banner"` menu bar with a search box, previous and next links, a footer and trailing scripts. The chrome is synthetic, written for this benchmark; it is not a copy of the published book's pages. Four collections are ingested from the same chapters:

| Corpus | File | Ingest path |
| --- | --- | --- |
| Markdown source | `.md` | Markdown chunker |
| HTML with `<main>`, cleaner on | `.html` | `to_text`, content root `<main>` |
| HTML without `<main>`, cleaner on | `.html` | `to_text`, no content root; chrome removed by skip rules |
| HTML with `<main>`, cleaner off | `.txt` | the same HTML bytes indexed as plain text |

Gold spans are placed in each corpus by matching the letters and digits of the original Markdown span against the indexed text (tags skipped and entities decoded in the raw corpus). The eval set is then created on the server, which pins anchors, and `reanchor` is run. Retrieval: k = 10, lite profile, rerank off.

## Results

| Corpus | Questions | Recall@1 | Recall@5 | Recall@10 | MRR@10 | Chunks |
| --- | --- | --- | --- | --- | --- | --- |
| Markdown source | 85 | 62.4% | 90.6% | 92.9% | 0.749 | 1026 |
| HTML with `<main>`, cleaner on | 85 | 65.9% | 90.6% | 95.3% | 0.769 | 899 |
| HTML without `<main>`, cleaner on | 85 | 63.5% | 91.8% | 94.1% | 0.754 | 899 |
| HTML with `<main>`, cleaner off | 85 | 67.1% | 92.9% | 94.1% | 0.772 | 1934 |

- Gold spans placed: 85 of 85 in every corpus. `reanchor` reports every anchor current (106 spans in Markdown and raw, 105 in the cleaned corpora where two adjacent spans merge), 0 moved, 0 changed, 0 stale.
- Recall does not separate the corpora. Cleaner on vs off at recall@1 differs on 25 questions, 12 one way and 13 the other; at recall@10 on 3 (2 and 1). None of the differences is beyond chance at n = 85.
- The cleaner halves the index: 1934 chunks with the cleaner off, 899 with it on (−54%). The extra chunks are table-of-contents, menu, script and footer text. They cost ingest time, embedding memory and context budget, and they show tags in snippets, but on this corpus they rarely outrank chapter text.
- Without `<main>` the skip rules alone give the same result as the `<main>` root: all 55 documents have the same cleaned text and the same title, and both corpora have 899 chunks. The inputs to retrieval are equal, so the gap between those two rows (2 questions at recall@1, 1 at recall@10) is the noise floor of two separately built indexes (ingest order and tie-breaking), not an effect of the cleaner. The other gaps in the table are of the same size.

## Limits

- `reanchor` remaps within one document, and a document's identity follows its uri. The `.md`, `.html` and `.txt` files are different documents, so anchors cannot be carried across formats by `reanchor`; each corpus gets its spans by placement, and `reanchor` then confirms them on the server.
- The chrome is synthetic and small next to a chapter. Real sites with heavier boilerplate (long footers, cookie walls, related-article lists) may show a recall effect that this corpus does not.
