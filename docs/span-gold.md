# Span gold

A span-gold file says, for each question, which exact passages of which files answer it. It is the label format for grounding benchmarks: a system's cited spans can be compared with it without Lumen. The format is `lumen-span-gold/0.1`, one JSON object per line. The schema is [`schemas/span-gold-0.1.json`](../schemas/span-gold-0.1.json) (JSON Schema 2020-12), and [`schemas/examples/span-gold-0.1.json`](../schemas/examples/span-gold-0.1.json) is one item.

## Items

| Field | Meaning |
| --- | --- |
| `format` | `lumen-span-gold/0.1` |
| `id` | unique within the file |
| `question` | the question as asked |
| `answerable` | `false` when the sources do not answer it; `spans` must then be `[]`, and must be non-empty otherwise |
| `label_type` | who made the label, in the claims-ledger vocabulary: `human-labelled`, `model-judged`, `synthetic-retrieval-labelled` or `constructed` |
| `spans[]` | `{source, revision?, selector}`; `source` is a path relative to a root folder, or absolute; `revision` is free text such as a commit id |

`selector` is the same pair as in an evidence record ([evidence contract](evidence-contract.md#selectors)): a `TextQuoteSelector` with `exact`, `prefix` and `suffix`, then a `TextPositionSelector` with `start` and `end` in Unicode code points into the normalised file ([ADR 0003](adr/0003-spans-tokens-and-offsets.md)). Unknown fields are refused everywhere.

## Checking a file

```
uv run lumen-lab span-gold check gold.jsonl
uv run lumen-lab span-gold check gold.jsonl --root path/to/corpus
```

Run from `python/`. Each item is validated against the schema, and every span's `end - start` must equal the length of `exact`. With `--root`, each source is read, normalised as ingest does, and `exact` must be at `start..end`. A file that is not there is a problem of that item. Problems are printed as `FILE:LINE ID: message`, followed by a count. The command exits 0 when every item passes, 1 when any fails, and 2 when the file cannot be read or a line is not JSON.

The constructed fixture in `python/tests/fixtures/span-gold/` has two answerable items and one unanswerable one over a short handbook. It is a format test, not a benchmark.
