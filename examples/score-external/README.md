# Score another system's retrieval

This example scores retrieval results from a pipeline Lumen did not run. The gold evidence is a set of character spans in the source documents, so two chunkers can be compared on the same ground truth, question by question.

| File | What |
| --- | --- |
| `docs/` | three short handbook pages |
| `eval-set.json` | an eval bundle: the documents, seven questions and their gold spans (one question has no answer) |
| `toy_pipeline.py` | a stand-in retriever with two chunkers: fixed 120-character windows and paragraphs |
| `results-*.jsonl` | its output, one line per question |

## Run it

From `python/`:

```
uv run lumen-lab score-external ../examples/score-external/results-paragraphs.jsonl \
  --bundle ../examples/score-external/eval-set.json --budget 60 \
  --baseline ../examples/score-external/results-fixed-120.jsonl
```

The report gives recall at the token budget, context precision, MRR and nDCG@10 with bootstrap 95% intervals, then a paired comparison with the baseline and the questions where evidence was lost or gained. Here the fixed windows cut the severity-one sentence in half, so the paragraph chunker gains that question. Seven hand-written questions give very wide intervals; the example shows the mechanics, not a result.

To regenerate the results: `python ../examples/score-external/toy_pipeline.py --chunker paragraphs --out results-paragraphs.jsonl`.

## Results format

Version 1.0, frozen: the JSON Schema is [`docs/schema/score-external-v1.json`](../../docs/schema/score-external-v1.json) and the versioning policy is in [`docs/score-external-format.md`](../../docs/score-external-format.md). Each line may carry `"version": "1.0"`; a line without it is read as 1.0.

One JSON object per line. `id` is the case id from the eval set; `question` with the exact question text also works. `passages` are in rank order, and each passage is one of:

```
{"text": "passage text"}
{"document": "docs/backups.md", "text": "passage text"}
{"document": "docs/backups.md", "start": 120, "end": 310}
```

- `text` is located in the documents: first an exact match, then a match that ignores differences in whitespace. Giving `document` limits the search to that document. Passages that cannot be located still use the budget but count as no evidence, and the report says how many there were.
- `document` matches a document id, its URI, or the end of its URI (`backups.md` matches `/srv/docs/backups.md`).
- `start` and `end` are character offsets (Unicode code points, end exclusive) into the document text as Lumen stored it.
- Tokens are counted the same way as Lumen's packer. Passages are packed in rank order until the budget is full; overlapping passages pay only for their new text.

## Your own data

1. Ingest your documents into Lumen and build an eval set (`lumen-lab testset`, then review it in Lab → Test sets).
2. Export it once: `uv run lumen-lab export-eval-set --collection docs --eval-set my-set --out my-set.json`.
3. Run your pipeline on the questions in `my-set.json` and write results in the format above.
4. `uv run lumen-lab score-external results.jsonl --bundle my-set.json`, with `--baseline` for a second run and `--rows` for per-question scores.

Context precision here is rank-aware: the mean, over the packed passages that contain gold evidence, of the precision at that passage's rank. It rewards evidence placed above noise.
