# Evidence records

An evidence record, `lumen-evidence/0.1`, holds one verified answer in a form you can store and check again later. It keeps the answer, its verdicts, the passages, and for each supported sentence a W3C quote selector and position selector into the passage or source file. The full field list is in `docs/evidence-contract.md`. The schema is `schemas/evidence-0.1.json`.

## Make records

```
lumen verify request.json --out report.jsonl
lumen evidence record --request request.json --report report.jsonl --out evidence.jsonl
```

Add `--created-at 2026-11-30T12:00:00Z` when the output must be the same on every run. Add `--certificate certificate.json` to refuse any record whose report was not checked under that certificate. The command reads local files only and exits 0 when done or 2 on bad input.

## What a record promises

- Every evidence item names a `sources[].id`, so a quote can be traced to its passage and, when the passage came from a file, to that file and revision.
- When a passage has an `offset`, positions are in source-file coordinates, so a later reader can open the file and find the quote.
- Prefix and suffix context (up to 48 characters each side) lets the quote be found again after the file changes.
- Readers refuse unknown fields, and a record read and written again is byte-identical.

## Check records against the files

```
lumen evidence check evidence.jsonl --root path/to/repo
```

Each quote is looked up in its file again and reported as `intact`, `moved`, `changed`, `lost`, `missing` or `unanchored` (no file named). The exit code is 0 when nothing is stale, 1 when anything moved, changed, was lost or is missing, and 2 on bad input, so the command can gate CI. Add `--json` for a machine-readable report.

On the revision corpus (four Rust sources, each span cited against one revision and checked against the next), the command agrees with the constructed verdict on 2,511 of 2,511 scored spans. Spans whose text was reworded or rewritten are reported as `moved`, `changed` or `lost` but not scored until people label them. See `benchmarks/results/m40-evidence-recheck.md`.

## Send records to a tracing tool

`lumen evidence export evidence.jsonl --otlp trace.json` writes the records as an OTLP/JSON trace with OpenInference span kinds: the answer as a guardrail span, the passages as a retriever span and one evaluator span per sentence. Post the file to a collector's `/v1/traces` or point its `otlpjsonfile` receiver at it; Lumen opens no connection. A manual CI job posts an exported file to Jaeger and checks that it shows every span (`machine-checks.yml`, job `trace-collector`). `lumen evidence import trace.json` turns the trace back into the same records. See `docs/evidence-contract.md#tracing-export`.

## Span gold

Labels for grounding benchmarks use the same selectors. A `lumen-span-gold/0.1` file lists, per question, whether it is answerable and the exact spans that answer it, with who made the label. `uv run lumen-lab span-gold check gold.jsonl --root corpus/` validates it and checks every offset. See `docs/span-gold.md`.

## Certificates

`schemas/certificate-1.json` describes the full certificate file written by `lumen certify issue`. A record carries only a short `certificate` block with the file's SHA-256, preset, α, δ, threshold and whether the answer was released.
