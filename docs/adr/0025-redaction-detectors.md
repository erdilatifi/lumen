# 0025: A learned redaction detector may only add to the rules, and a configured one that fails stops the share

Status: accepted for the engine, 2026-12-22. No tagger is selected, published or downloaded by Lumen.

## Context

Claims are redacted before they are previewed or packaged. The detectors are patterns for contact details, account and document numbers, dates of birth and secrets, cues around a value such as a title or a label, and repetition of a value found once. A name with no title or label can pass all of them.

A token classification model can find such names. It can also miss what the rules find, be absent, or fail while running. A reviewer who consents to a preview has to be able to rely on what made it.

## Decision

- **Off by default.** `LUMEN_TAGGER` names the tagger, either `onnx:<folder>` or a folder name under `<models dir>/taggers/`. Unset or empty means rules only, with output and `redactor` version unchanged.
- **Additive by construction.** The rules run first, exactly as without a tagger. Tagger findings are then merged into their result, and merging only unions overlapping spans. A tagger cannot remove or shorten a redaction.
- **Fail closed.** A configured tagger that cannot be loaded, does not match its `SHA256SUMS`, returns an error, returns the wrong output shape, a score that is not a number or a span outside the text makes preview and packaging fail with an error that names the cause. Lumen does not fall back to the rules, because the reviewer was told a tagger would read the text. The tagger is loaded once per process, so a repaired folder needs a restart.
- **The version names the model.** With a tagger the `redactor` is `rules-N+tagger@<hash>`, the first eight characters of a hash over the three model files. It is part of the content hash of a claim, so changing, adding or removing a tagger asks for a new preview and consent.
- **What is taken from the model.** The model reads the original text. Of its labels, the candidates are names at a score of 0.80 or more, and addresses at that score: streets, postcodes and coordinates, and a city, state, county or country within 25 characters of one. Contact details and numbers stay with the rules.
- **The engine reshapes and filters the candidates.** `refine` in `crates/lumen-server/src/redaction/names.rs` trims a candidate to its letters and digits, widens it to whole words, joins neighbours and takes in the capitalised words and name particles beside it, and for an address numbers too. Each candidate remembers whether the labels that went into it include `first_name`, only `last_name`, or no name label, and joining keeps that, also when a name is joined to an address. A candidate with a `first_name` is never dropped. One whose only name label is `last_name` is dropped only when it reads as a company: a company name, words joined by `&`, or a value after words such as "shares of". One with no name label is also dropped after words such as "book" or "reading", and, without a digit, when it ends in, or is followed by, a street or place word such as Street, Hill, Park or Hall, or has up to three words with no postcode after it and no word such as address or lives before it. So a street or a title that the tagger calls a name is hidden. The tagger hides nothing for a dropped candidate. Apart from what the tagger misses or scores below 0.80, a person the rules do not hide therefore stays visible only when the tagger gives them no `first_name` and the candidate reads as a company, when it gives them no name label and the candidate is dropped by one of the signs above, or when it gives them only a label that makes no candidate, such as a company name or a city with no address near it.
- **One decoder.** Window splitting (120 words, 30 overlapping), halving of a window over 512 tokens, softmax, grouping of `B-` and `I-` labels and the merge of overlapping windows follow `python/lumen_lab/pii/tagger.py`, with byte offsets in place of character offsets. A parity test compares the two on fixtures written by the Python decoder.

## Consequences

- A tagger folder holds `model.onnx`, `tokenizer.json`, `config.json` and `SHA256SUMS`, as written by `python/lumen_lab/pii/export_tagger.py`. `SHA256SUMS` detects a damaged or partly replaced folder. It does not authenticate one: whoever can write the folder can write the sums.
- No accuracy claim is made here. The parity fixtures use a synthetic model with random weights and a character tokenizer. They check the decoding, offsets and loading, not how well any model finds personal data.
- Not yet measured with a real exported model in this engine: agreement with the Python decoder on its tokenizer, speed, memory use and redaction quality. Those need a selected build and its own recorded evaluation.
