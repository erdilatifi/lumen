# Blind claim audit

Each item is one answer sentence from a saved stage-2 run on dev-tier cases,
shown with the passages it cites.
The verifier's stored verdict, the run and the case are in `key.json`; do not open it before labelling.

1. Reviewer 1 labels `sheet-r1.md` into `labels-r1.csv`;
   reviewer 2 labels `sheet-r2.md` (same items, other order) into `labels-r2.csv`.
   Fill the `label` column; `note` is optional except for `skip`.
2. `uv run lumen-lab claim-labels --dir <this folder>` prints agreement and writes `adjudication.csv`.
3. Decide each disagreement in `adjudication.csv`, then run again with `--adjudication adjudication.csv`.

## Rubric

Label each sentence against the cited passages only, as shown. Do not use outside knowledge.

- `supported`: the passages state everything the sentence says.
- `partial`: they state some of it and not the rest.
- `unsupported`: they state none of it, or contradict it.
- `skip`: the sentence is not a statement (a fragment, a heading); say why in the note.

A sentence that says the sources do not answer is labelled on what it claims about the sources.

## Note (2026-11-22)

The sentences come from each answer's full draft, which is what the verifier checks sentence by sentence. This audit measures the verifier's verdicts, so it reads the draft on purpose. The sheet tool now refuses to overwrite a labels file that holds any label.
