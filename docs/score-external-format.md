# score-external results format, version 1

`lumen-lab score-external` reads retrieval results from a system Lumen did not run. The results file is the one input format in Lumen that other people's code writes, so it is frozen and versioned. The current version is **1.0**.

- Schema: [`schema/score-external-v1.json`](schema/score-external-v1.json) (JSON Schema 2020-12, one object per JSONL line).
- Worked example: [`examples/score-external`](../examples/score-external/README.md).
- Contract tests: `python/tests/test_external_contract.py`.

## The format

One JSON object per line; blank lines are skipped.

| Field | Type | Required | Meaning |
| --- | --- | --- | --- |
| `version` | string `1.N` | no, defaults to `1.0` | results format version |
| `id` | string | `id` or `question` | case id from the eval bundle |
| `question` | string | `id` or `question` | exact question text, compared after collapsing whitespace and lower-casing |
| `passages` | array | yes | passages in rank order, best first; `[]` means nothing was retrieved |

Each passage is an object with `text`, or with `document`, `start` and `end`, or with all four.

| Field | Type | Meaning |
| --- | --- | --- |
| `text` | string | located by exact match, then by a match that ignores whitespace differences |
| `document` | string | document id, URI, or the end of a URI |
| `start`, `end` | integers ≥ 0 | code-point offsets into the stored document text, end exclusive; both or neither, and they need `document` |

Fields not listed are ignored.

## What a reader does with a bad file

The whole file is checked before anything is scored. The first problem stops the run with exit status 1 and one message that names the line and the field, for example:

```
results.jsonl: line 3.passages[0]: give both start and end, or neither
results.jsonl: line 1.version: '2.0' is not supported; this lumen-lab reads results format 1.x
```

## Versioning policy

- **Patch-level wording** changes to this page or the schema descriptions do not change the version.
- **Minor versions (1.1, 1.2, ...)** may only add optional fields. A file valid under 1.0 stays valid and scores the same under every 1.x reader. A 1.x reader accepts any `1.N` version string and ignores fields it does not know, so a file written for a newer minor version still scores under an older reader, without the new fields.
- **A major version (2.0)** is required for anything else: removing or renaming a field, making a field required, changing a type, or changing how an existing field is located or scored. A new major version gets a new schema file (`score-external-v2.json`), the reader keeps accepting 1.x for at least one release after 2.0 ships, and the change is recorded in an ADR and the changelog.
- A reader rejects a major version it does not know rather than guessing.

## What is not covered

- The eval bundle (`--bundle`) is written by `lumen-lab export-eval-set`, not by other systems, and is not part of this contract.
- The Markdown report and the `--rows` JSONL are outputs for people and may change between releases.
- Scores can change between releases if the token counter or the metrics change; those changes are listed in the changelog. The format version only promises that the same file is read the same way.
