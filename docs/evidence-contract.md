# Evidence contract

A `lumen-verify/0.1` report answers the caller of one request. An evidence record, `lumen-evidence/0.1`, is the same result shaped to be stored, shared and checked again later. Each record is one JSON object for one verified answer. A file of records is JSONL. The schema is [`schemas/evidence-0.1.json`](../schemas/evidence-0.1.json) (JSON Schema 2020-12). A complete example is [`schemas/examples/evidence-0.1.json`](../schemas/examples/evidence-0.1.json), built from the request and report next to it.

## Writing records

```
lumen verify request.json --out report.jsonl
lumen evidence record --request request.json --report report.jsonl --created-at 2026-11-30T12:00:00Z --out evidence.jsonl
```

Requests and reports can be one JSON object or JSONL. They are matched by position, and different counts are refused. `--created-at` takes an RFC 3339 time and is written back in UTC with milliseconds. Without it, the current time is used. Pass it when the output must be reproducible. The command reads local files only. It exits 0 when done and 2 on bad input.

`--certificate certificate.json` loads a `lumen-certificate/1` file with the same checks `lumen verify --certificate` uses. A record is then written only if its report carries a `certificate` block whose `sha256` equals the file's `certificate_sha256`. Anything else exits 2.

## Fields

| Field | Meaning |
| --- | --- |
| `format` | `lumen-evidence/0.1` |
| `id` | the report id, else the request id, else `ev-` and the first 16 hex characters of SHA-256 over `created_at` and the answer |
| `created_at` | RFC 3339, UTC, milliseconds |
| `question` | optional |
| `answer`, `status`, `verified_text`, `verifier` | as in the report; `verifier` is copied unchanged |
| `sources[]` | `{id, text, source?, revision?, offset?}`, one per passage; text-only passages get the ids `p1`, `p2`, ... by position |
| `claims[]` | `{index, start, end, text, verdict, score, probability?, reasons, evidence[]}`, one per answer sentence |
| `claims[].evidence[]` | `{source, score, selector}`; `source` is a `sources[].id` |
| `certificate` | optional `{format, sha256, preset, alpha, delta, threshold, released, monitor?}`, copied from the report |

## Selectors

`selector` is an array of two [W3C Web Annotation](https://www.w3.org/TR/annotation-model/#selectors) selectors:

```json
[
  {"type": "TextQuoteSelector", "exact": "It abstains when the evidence is weak ...", "prefix": "Lumen is a self-hosted RAG engine. ", "suffix": ""},
  {"type": "TextPositionSelector", "start": 155, "end": 225}
]
```

Offsets are Unicode code points into normalised text ([ADR 0003](adr/0003-spans-tokens-and-offsets.md)). When the passage has an `offset`, the position is in source-file coordinates (`offset + start`). Otherwise it is relative to the passage text. `prefix` and `suffix` hold up to 48 code points of passage text on each side, the width the store uses to re-anchor spans after re-ingest.

## Reading records

Unknown fields are refused in the record, its sources, claims, evidence, selectors and certificate block. The JSON Schema refuses them everywhere, including in `verifier`. A record that is read and written again is byte-identical. The Rust types are `lumen_verify::contract::Record` and its parts.

## Checking records again

```
lumen evidence check evidence.jsonl --root path/to/repo
lumen evidence check evidence.jsonl --root path/to/repo --json
```

For each evidence item whose passage names a `source` file, the command reads that file under `--root` (or at its absolute path), normalises it as ingest does, and gives one verdict. It uses `lumen_core::span::reanchor`, the same code the store uses when a file is ingested again, and the verdicts of the citation audit (`docs/citation-audit.md`).

| Verdict | Meaning |
| --- | --- |
| `intact` | the quote is still at its position; `context_changed` is set when the prefix or suffix around it differs |
| `moved` | the quote is found verbatim elsewhere (`new_start`, `new_end`); `repeated` is set when it occurs more than once |
| `changed` | only a close match is found; `proposed` holds the text there |
| `lost` | no match |
| `missing` | the file is not there |
| `unanchored` | the passage names no file, so there is nothing to check |

A passage without an `offset` has positions relative to the passage, which say nothing about the file. Its quote is searched for, and is `intact` at the found position when it is there verbatim.

The command prints one line per item that needs attention and a count per verdict. `--json` prints `{"summary", "findings"}` instead. It exits 0 when every item is `intact` or `unanchored`, 1 when any is `moved`, `changed`, `lost` or `missing`, and 2 on unreadable or invalid records. It reads local files only.

## Tracing export

`lumen evidence export` writes records as an OTLP/JSON trace file, so an OpenTelemetry collector can show them: the `trace-collector` job of `machine-checks.yml` posts an exported file to Jaeger and checks that every span is shown (run 47800040999). Phoenix and Langfuse take OTLP/HTTP too but have not been run against it. The layout is `lumen-otel/0.1`, versioned apart from the record format. The schema is [`schemas/otel-0.1.json`](../schemas/otel-0.1.json), and [`schemas/examples/otel-0.1.json`](../schemas/examples/otel-0.1.json) is the export of the example record.

```
lumen evidence export evidence.jsonl --otlp trace.json
lumen evidence import trace.json --out evidence.jsonl
```

Each record is one trace under the scope `{name: "lumen.evidence", version: "0.1"}`. Span kinds follow OpenInference.

| Span | Kind | Attributes |
| --- | --- | --- |
| `lumen.verify` (root) | `GUARDRAIL` | `input.value` the answer, `output.value` the verified text, `lumen.otel.version`, `lumen.evidence.format`, `lumen.record.id`, `lumen.record.created_at`, `lumen.status`, `lumen.question` when set, `lumen.verifier` and `lumen.certificate` as JSON text |
| `lumen.sources` | `RETRIEVER` | `retrieval.documents.N.document.id`, `.content` the passage text, `.metadata` JSON text with `source`, `revision` and `offset` when the passage has them |
| `lumen.claim`, one per claim | `EVALUATOR` | `input.value` the sentence, `lumen.claim.index`, `.start`, `.end`, `.verdict`, `.score`, `.probability` when set, `.reasons` as an array, and per evidence item `lumen.evidence.N.source`, `.score`, `.exact`, `.prefix`, `.suffix`, `.start`, `.end` |

Attribute values are OTLP `AnyValue`s: offsets are `intValue` (a decimal string), scores `doubleValue`. The trace id is the first 16 bytes of the SHA-256 of the record, and span ids are derived from it, so exporting the same record twice gives the same file. Span start and end times are `created_at`. `import` rebuilds the records byte for byte and refuses a trace whose `lumen.otel.version` it does not know.

Lumen sends nothing. Export is a file; the export is off unless you run the command. To load it into a collector, post it to the OTLP/HTTP endpoint:

```
curl -X POST http://localhost:4318/v1/traces -H "Content-Type: application/json" --data-binary @trace.json
```

or let the collector read it with the `otlpjsonfile` receiver, which takes one trace document per line, as `export` writes it:

```yaml
receivers:
  otlpjsonfile:
    include: ["/data/traces/*.json"]
```

## Certificate files

The full certificate written by `lumen certify issue` has its own schema, [`schemas/certificate-1.json`](../schemas/certificate-1.json), so a certificate can be checked without Lumen. `certificate_sha256` is the SHA-256 of the file with that field empty. The example in `schemas/examples/certificate-1.json` comes from a simulation trial (`issued_at: "simulation"`). It shows the shape and is not a measurement.
