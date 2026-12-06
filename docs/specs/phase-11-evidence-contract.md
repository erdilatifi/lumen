# Phase 11: evidence contract and tracing

Source: `docs/strategy/roadmap.md` §6 Phase 11, goal "portable records". Pass 2, revised after the review at the end of this file.

## Problem

A `lumen-verify/0.1` report says which sentence is supported by which passage, but it is shaped for the caller of one request. It cannot be stored and re-checked later: it names passages by request-local ids, carries no context around each quote, and does not say which revision of which file the quote came from. The certificate behind a report is a separate file with no schema. Tracing tools (Phoenix, Langfuse, any OTel collector) cannot read either. Gold spans for retrieval tests have no published format, so outside sets cannot be scored against Lumen and Lumen's own constructed set cannot be scored by others.

## Requirements

R1. Evidence record `lumen-evidence/0.1`, one JSON object per verified answer.
- Fields: `format`, `id`, `created_at` (RFC 3339, UTC, milliseconds), `question?`, `answer`, `status`, `verified_text`, `verifier` (the report's `verifier` object, unchanged), `sources[]`, `claims[]`, `certificate?`.
- `sources[]`: `{id, text, source?, revision?, offset?}`. Text-only passages get the ids `p1`, `p2`, ... by position, as in the report. The passage text is kept so a record can be read without the request.
- `claims[]`: `{index, start, end, text, verdict, score, probability, reasons, evidence[]}`. Each evidence item: `{source, score, selector}` where `source` is a `sources[].id` and `selector` is an array of two W3C Web Annotation selectors, each with its `type`: `{type: "TextQuoteSelector", exact, prefix, suffix}` then `{type: "TextPositionSelector", start, end}`. The quote is `exact`; there is no separate `quote` field.
- Offsets are Unicode code points into normalised text (ADR 0003). When the passage has an `offset`, the position selector is in source-file coordinates (`offset + start`), otherwise in passage coordinates. `prefix` and `suffix` are up to 48 code points of the passage text around the quote, the same width `Anchor::capture` uses.
- Unknown fields are refused on read (`deny_unknown_fields`); a record written and read back is byte-identical.

R2. Certificate record.
- `certificate` in a record: `{format: "lumen-certificate/1", sha256, preset, alpha, delta, threshold, released, monitor?}`, built from the report's `certificate` field.
- `lumen evidence record --certificate FILE` loads the file with the existing `lumen_certify::CertificateFile::load` checks and refuses a record whose `certificate.sha256` differs from the file's `certificate_sha256` (exit 2).
- The full `lumen-certificate/1` file gets a JSON Schema too, so certificates are portable on their own.

R3. Commands, all local, no network.
- `lumen evidence record --request R --report P [--certificate C] [--created-at T] [--out FILE]`: builds records from a verify request and report (JSON or JSONL, matched by position). Without `--created-at` the current time is used.
- `lumen evidence check RECORDS --root DIR [--json]`: the staleness re-check (R4).
- `lumen evidence export RECORDS --otlp FILE`: OTLP/JSON trace file (R5).
- `lumen evidence import FILE [--out FILE]`: OTLP/JSON back to records.

R4. Staleness re-check.
- For each evidence item with a `sources[].source`, read `--root/source` (or the absolute path), normalise, and decide as the citation audit does (`docs/citation-audit.md`): `missing` (file absent), `intact` (text at the position equals `exact`; flag `context_changed` when the prefix or suffix differs), `moved` (`reanchor` exact elsewhere; flag `repeated` when the quote occurs more than once), `changed` (`reanchor` fuzzy; give `proposed`), `lost`.
- A source without an `offset` has passage coordinates, which say nothing about the file: its quote is found with `reanchor` and reported `intact` at the found position when the text is there verbatim.
- Uses `lumen_core::span::reanchor`, the same code the store uses on re-ingest.
- Items without a `source` are reported as `unanchored` and do not fail the run.
- Exit 0 when all are intact, 1 when any is moved, changed, lost or missing, 2 on a bad input.

R5. OpenInference and OTel export `lumen-otel/0.1`, versioned apart from the record.
- One trace per record. Root span `lumen.verify` with `openinference.span.kind = GUARDRAIL`, `input.value` the answer, `output.value` the verified text. One child `lumen.sources` span (`RETRIEVER`) with `retrieval.documents.N.document.{id,content,metadata}`. One child `lumen.claim` span (`EVALUATOR`) per claim with `input.value` the sentence and `lumen.evidence.N.*` attributes for each evidence item.
- Scope `{name: "lumen.evidence", version: "0.1"}`; every root span also carries `lumen.otel.version = "0.1"` and `lumen.evidence.format`.
- Trace and span ids are derived from the record's SHA-256, so an export is deterministic. Span times are `created_at`.
- Lumen sends nothing. The file is posted to a collector's `/v1/traces` or read by the collector's `otlpjsonfile` receiver; the docs show both.
- `import(export(r)) == r` for every record, byte for byte after serialisation. Import refuses an unknown `lumen.otel.version`.

R6. Span-gold `lumen-span-gold/0.1`, JSONL, one item per question.
- `{format, id, question, answerable, label_type, spans[]}` with `label_type` from the claims-ledger vocabulary (`human-labelled`, `model-judged`, `synthetic-retrieval-labelled`, `constructed`). Each span: `{source, revision?, selector}` with the R1 selector pair. `answerable: false` requires `spans: []`.
- `lumen-lab span-gold check FILE [--root DIR]`: validates each item against the schema and, with `--root`, that every `exact` sits at its position in the normalised file. Exit 0, 1 (an item fails), 2 (unreadable).

R7. JSON Schemas (2020-12) in `schemas/`: `evidence-0.1.json`, `certificate-1.json`, `span-gold-0.1.json`, `otel-0.1.json` (the subset of OTLP/JSON Lumen writes). Each has committed examples in `schemas/examples/`. CI validates every schema against the 2020-12 metaschema and every example against its schema, in the existing Python job.

R8. Acceptance on the constructed set.
- `lumen-lab evidence-recheck --validate data/revisions` builds records from `validation_set` (M25 revision corpus), writes the new files to a temp root, runs the debug `lumen evidence check --json`, and scores each finding with `agrees` per stratum (T0, T1 exact, T1 moved, T4).
- It reports the agreement and the parity with the Python audit on the same items. The result is a `constructed` ledger row. CI runs the same path on a committed 12-item fixture.
- Round-trip acceptance: record → JSON → record, record → OTLP → record, and Python reading the Rust record against the schema, all on the committed examples and the fixture.

R9. Verify reports and verdicts do not change. Records are a separate output; the Phase 8 verdict-regression freeze stays green.

## Design

- `crates/lumen-verify/src/contract.rs`: record types and `Record::new(request, report, created_at)`. The certificate block comes from the report; the file check lives in the CLI because `lumen-certify` depends on `lumen-verify`.
- `crates/lumen-verify/src/recheck.rs`: `check(record, read) -> Vec<Finding>`.
- `crates/lumen-verify/src/otel.rs`: `export(&[Record]) -> Value`, `import(&Value) -> Result<Vec<Record>, OtelError>`. Attribute values use OTLP `AnyValue` (`stringValue`, `intValue` as a string, `doubleValue`, `boolValue`); reasons are an `arrayValue`.
- `crates/lumen-cli/src/evidence.rs`: the four subcommands; `main.rs` gains `Command::Evidence`.
- `python/lumen_lab/spangold.py`, `python/lumen_lab/evidence.py` (the acceptance run), CLI wiring in `cli.py`. `jsonschema` joins the dev group (pure Python, dev only).
- `schemas/` at the repository root; docs `docs/evidence-contract.md`, `docs/span-gold.md`, book page `docs/book/src/evidence.md`.

## Tests

- T1 contract: a request and report with a source offset, one without, and a text-only passage map to the committed example; read and write are byte-identical; an unknown field is refused.
- T2 certificate: a matching certificate is accepted; a different `sha256` is exit 2; `certificate-1.json` validates a certificate written by `lumen_certify`.
- T3 re-check: one fixture per verdict (intact, intact with context changed, moved, moved repeated, changed, lost, missing, unanchored) and the exit codes.
- T4 OTel: the export of the example equals the committed `otel` example; `import(export(r)) == r`; ids are stable across runs; an unknown version is refused; no network code is linked (the CLI test runs with no server).
- T5 schemas (Python): metaschema check; each example valid; a broken example (missing `selector`, `answerable: false` with spans) invalid.
- T6 span-gold: valid and invalid items; `--root` catches an offset that no longer holds.
- T7 acceptance: the fixture run in CI; the full run on `data/revisions` reported once.
- T8 freeze: the existing verdict-regression tests run unchanged.

## Owner items

- Pointing a live collector (Phoenix, Langfuse, Jaeger) at an exported file and confirming it renders: needs a running collector account or install the owner chooses.
- Human labels for the T2/T3 strata of the revision corpus, which the re-check cannot score without them.

## Review

Pass 1 (Elephant, the author, with the code in view):

1. Issue: the record named passages by request-local ids only. Why: `P1` means nothing after the request. Scenario: two records both cite `P1` from different files. Change: `sources[]` with `source`, `revision` and the text hash; evidence refers to it.
2. Issue: positions were passage-relative even when the passage came from a file at an offset. Why: the re-check reads the file, not the passage. Scenario: a passage at offset 4,000; every quote reads as `moved`. Change: R1 source coordinates when `offset` is known.
3. Issue: export ids were random. Why: the round-trip and golden tests need equal bytes, and a re-export should not duplicate traces in a collector. Change: ids from the record hash.
4. Issue: the re-check reimplemented anchoring. Why: two implementations drift. Scenario: the store calls a span `moved` and the re-check calls it `lost`. Change: R4 uses `lumen_core::span::reanchor`.

Pass 2 (Goldfish, a fresh reader given only this file):

1. Issue: "round-trip" was undefined for OTel, where attributes are flat. Why: a record with nested evidence can lose order or types. Scenario: an integer score imported as a string. Change: R5 names the attribute layout and the `AnyValue` types; T4 compares bytes.
2. Issue: `created_at` made the record non-deterministic. Why: golden tests would fail every run. Change: `--created-at`, used by every test.
3. Issue: a record without a file path had no defined re-check result. Why: text-only passages are the common case in `lumen verify`. Change: `unanchored`, not a failure.
4. Issue: the acceptance number could be read as a measure of real document drift. Why: the revision corpus is constructed. Change: R8 labels it `constructed` and states the strata scored.

The review stops at pass 2: its findings are changes to this text, not open questions.
