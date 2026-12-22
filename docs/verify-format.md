# lumen-verify/0.1

The request and report format of `lumen verify` and `POST /v1/verify`. Version 0.1 is final: a later change that a 0.1 reader cannot ignore gets a new version string. The draft it grew from, `docs/strategy/verifier-interface.md`, stays as history; the differences are listed at the end.

Offsets count Unicode code points, as W3C `TextPositionSelector` does. Text is used exactly as sent: no line-end folding, no removal of invisible characters. Every offset slices the caller's own string, and every `quote` is an exact substring of the passage that was sent.

## Request

```json
{
  "format": "lumen-verify/0.1",
  "id": "case-0042",
  "question": "When was the retry limit raised?",
  "answer": "The retry limit was raised to 5 in version 2.3. It applies to all clients.",
  "passages": [
    {
      "id": "p1",
      "text": "Version 2.3 raised the retry limit from 3 to 5.",
      "source": "changelog.md",
      "revision": "sha256:9f2c",
      "offset": 1180
    }
  ],
  "citations": [{ "sentence": 0, "passages": ["p1"] }],
  "options": { "mode": "default", "language": "en" }
}
```

| Field | Required | Meaning |
| --- | --- | --- |
| `format` | yes | Exactly `lumen-verify/0.1`. Any other value is `invalid-request`. |
| `id` | no | A string, echoed in the report. |
| `question` | no | Used as the engine uses it: a question word in a sentence does not count as unmatched, and the question is part of the sentence's context. Not echoed. |
| `answer` | yes | The text to check. Must not be empty after trimming. `[S1]`-style tags are removed from the checked text and never select passages. |
| `answer_sentences` | no | The caller's split as `[start, end]` code-point pairs: sorted, not overlapping, `start < end ≤ length`, each with a letter or digit. Without it Lumen splits. |
| `passages` | yes | At least one. Objects `{id, text, source?, revision?, offset?}`, or plain strings, where string `i` gets the id `p{i+1}`. Ids are unique and not empty. |
| `passages[].source`, `revision` | no | Strings, echoed on every evidence span from that passage. |
| `passages[].offset` | no | Where `text` starts in its source document, in code points. Added to evidence offsets as `source_start` and `source_end`. |
| `citations` | no | `[{sentence, passages}]`. A cited sentence is checked against its cited passages only; every other sentence against all passages. Indices and ids must exist. |
| `options.mode` | no | `default`, the only mode in 0.1. |
| `options.assurance` | no | `standard` (default), `exact` or `high`. With `high`, sentences scored inside the cascade band are judged again by the cascade backend (see [High assurance](#high-assurance)). With `exact`, `answer_sentences` is rejected, `citations[i].sentence` and the sentence limit refer to the exact splitter's sentences, and no model runs (see [Exact assurance](#exact-assurance)). |
| `options.language` | no | A BCP 47 tag. `en` and `en-*` are English; any other tag makes every sentence `uncertain` with `unsupported_language`. |

Unknown fields are rejected, so a misspelt `citation` cannot silently drop the citations.

### Limits

64 passages, 200 answer sentences and 1 MB per request by default (`LUMEN_VERIFY_MAX_PASSAGES`, `LUMEN_VERIFY_MAX_SENTENCES`, `LUMEN_VERIFY_MAX_BYTES`; the CLI also takes `--max-passages`, `--max-sentences`, `--max-bytes`). Over a limit is `too-large`.

## Report

```json
{
  "format": "lumen-verify/0.1",
  "id": "case-0042",
  "verifier": {
    "name": "lumen-verify",
    "version": "0.1.0",
    "backend": "nli-deberta-v3-xsmall",
    "backend_sha256": "…",
    "calibration": null,
    "mode": "default",
    "uncertain_margin": 0.35
  },
  "status": "unsupported",
  "sentences": [
    {
      "index": 0, "start": 0, "end": 47,
      "text": "The retry limit was raised to 5 in version 2.3.",
      "verdict": "uncertain", "score": 0.53, "probability": null,
      "reasons": ["low_margin"],
      "evidence": [
        { "passage": "p1", "start": 0, "end": 47, "quote": "Version 2.3 raised the retry limit from 3 to 5.", "score": 0.53,
          "source": "changelog.md", "revision": "sha256:9f2c", "source_start": 1180, "source_end": 1227 }
      ]
    },
    {
      "index": 1, "start": 48, "end": 74,
      "text": "It applies to all clients.",
      "verdict": "unsupported", "score": 0.04, "probability": null,
      "reasons": ["no_entailing_passage"], "evidence": []
    }
  ],
  "summary": { "supported": 0, "partial": 0, "unsupported": 1, "contradicted": 0, "uncertain": 1 },
  "verified_text": ""
}
```

The numbers in this example are illustrative.

| Field | Meaning |
| --- | --- |
| `verifier.backend` | The backend that ran. A server never falls back to another model for `/v1/verify`. |
| `verifier.backend_sha256` | Hex SHA-256 of the backend's `model.onnx`; `null` for `lexical`. |
| `verifier.assurance` | `exact` or `high`; absent for `standard`, so a standard report keeps its bytes. |
| `verifier.escalation` | High only: `backend`, `backend_sha256` (`null` when nothing escalated, since the backend never loaded), `low`, `high` and `escalated`, the count of sentences the cascade backend judged. |
| `verifier.calibration` | Always `null` in 0.1. |
| `verifier.uncertain_margin` | The margin above the supported threshold inside which an entailed sentence is `uncertain` (below). |
| `sentences[].start`, `end` | Code points in `answer`; `text` is the exact substring. |
| `sentences[].score` | The raw backend score, rounded to 4 decimals. **Not a probability.** For a clause-decided sentence it is the weakest clause's score. |
| `sentences[].probability` | Always `null` in 0.1. |
| `sentences[].backend` | High only: the backend whose score and thresholds decided this sentence; absent for skipped sentences and for other presets. |
| `sentences[].evidence[]` | `passage`, `start`, `end` (code points in the passage), `quote` (the exact passage substring), `score`, and `source`, `revision`, `source_start`, `source_end` when the passage gave them. |
| `status` | One word for the whole answer (below). |
| `summary` | Sentence counts per verdict. |
| `verified_text` | The `answer` substrings of the `supported` sentences, joined by one space, or `""`. |
| `certificate` | Present only when a certificate is enforced (`lumen verify --certificate` or `lumen serve --certificate`): `sha256`, `preset`, `alpha`, `delta`, `threshold`, and `released`, true when any sentence is supported with a support score at or above the threshold. `verified_text` then holds only those released sentences. |

### Verdicts

| Verdict | When |
| --- | --- |
| `supported` | A passage quotes the sentence, or entails it with a score at or above the supported threshold plus `uncertain_margin`, and no guard fired. |
| `uncertain` | Entailed, but the score is below the threshold plus the margin (`low_margin`); or the sentence is not checkable or not English. Never shown as supported. |
| `partial` | Some of the sentence is supported and some is not, or a number or name in it is missing from the evidence. |
| `unsupported` | No passage entails the sentence. |
| `contradicted` | A passage contradicts it: a conflicting number, a swapped word or a flipped negation. |

The supported threshold is 0.6 for `lexical` and 0.5 for NLI backends. The margins are 0.30 for `lexical`, fitted on 100 dev claims with one labeller and labelled exploratory (`benchmarks/results/verifier-margin.md`), and 0.35 for NLI backends, chosen in M57 as the value with the best LLM-AggreFact dev balanced accuracy among those that keep the error rate of answers released with a `supported` sentence at or below 5% on the RAGTruth QA fit split (`benchmarks/results/aggrefact-2026-12-07-ablation.md`).

### Reasons

| Reason | When |
| --- | --- |
| `not_checkable` | No content word and no number after removing citation tags, or a social phrase such as "Thanks!". Verdict `uncertain`, no model call. |
| `unsupported_language` | Not English, by `options.language` or by a word and script heuristic. Verdict `uncertain`, no model call. Takes the place of `not_checkable` when both apply. |
| `low_margin` | Entailed, but inside the margin. |
| `weakest_clause` | The sentence was decided clause by clause; its score is the weakest clause's. |
| `no_entailing_passage` | `unsupported`, and no evidence span reaches the partial threshold. |
| `number_mismatch` | `partial` with an unmatched number, or `contradicted` by a number. |
| `entity_mismatch` | `partial` with an unmatched name or word, or `contradicted` by a swapped word; every `contradicted` sentence has at least one reason. |
| `negation_mismatch` | `contradicted` by a flipped negation. |
| `unit_mismatch` | `contradicted` by a unit: the same thing with a different unit, such as 512 KB against 512 MB, or 8 percent against 8 dollars. |
| `date_mismatch` | Reserved: this guard ships off and fires only in `lumen lab guards`. Its meaning: a date or a year after a preposition differs from the evidence in the same slot. |
| `version_mismatch` | Reserved: this guard ships off and fires only in `lumen lab guards`. Its meaning: a release or edition of the same named thing differs from the evidence. |
| `identifier_mismatch` | Reserved: this guard ships off and fires only in `lumen lab guards`. Its meaning: a code identifier, path, flag or error code differs from the one the evidence names in the same slot. |
| `not_verbatim` | Exact only: the sentence is not found word for word in any searched passage. Score 0, no evidence. |
| `context_partial` | Exact only: the match is not a whole passage sentence, or sits at a cut passage edge. |
| `context_entity` | Exact only: the match differs in case or a character, the sentence opens with an anaphor, or a heading or introducer names something not in the question or answer. |
| `context_attribution` | Exact only: the passage or the answer quotes the words, or the sentence before them attributes them. |
| `context_condition` | Exact only: the passage sentence is a question, or the sentence before sets a condition. |
| `context_negation` | Exact only: a neighbouring passage or answer sentence, the introducer or the heading negates or refutes it. |
| `context_scope` | Exact only: an introducer, or a scope, supersession, year or version cue limits it. |
| `context_repeated` | Exact only: the words occur more often than the matcher counts. |

Reasons are listed in this table's order, each once.

### Exact assurance

`options.assurance: "exact"` (or `lumen verify --assurance exact`) releases a sentence only when its words appear verbatim in a passage and no context rule fires on any occurrence. Matching is on normalised text (zero-width characters removed, curly quotes and dashes folded, whitespace runs collapsed, ASCII case ignored; no NFC or NFKC) and reports offsets into the original passage. The answer is split by the exact splitter, the same in Rust and in the Python re-checker (`lumen-lab exact-recheck`), so a caller cannot cut a sentence away from its context.

| Outcome | Verdict | Score | Reasons |
| --- | --- | --- | --- |
| Not English or not checkable | `uncertain` | as in standard | `unsupported_language` or `not_checkable` |
| No verbatim occurrence | `uncertain` | 0 | `not_verbatim` |
| Occurrence, a context rule fired | `uncertain` | 1 | the context reasons |
| Occurrence, no rule fired | `supported` | 1 | none |

The score is the match indicator; the verdict carries the release decision. `verifier.backend` is `exact`, `backend_sha256` is `null`, `uncertain_margin` is 0. `options.mode` is validated and echoed but has no effect. Status, summary and `verified_text` follow the rules below unchanged. The rules and cue lists (`configs/exact-cues.json`) are specified in `docs/specs/phase-04-exact-assurance.md` §4.3.

### High assurance

`options.assurance: "high"` (or `lumen verify --assurance high`) runs the configured verifier first. Every checkable sentence whose rounded score falls in `[low, high)` of `verify.cascade` is judged again by the cascade backend, and that backend's score, thresholds and margin decide it. Sentences outside the band keep the first verdict. The cascade backend loads lazily, at most once per process, and only when a sentence lands in the band. Before it loads, a memory check needs four times the weight size plus 384 MB of free RAM. A missing backend is `backend-unavailable`, one that does not fit is `does-not-fit`; there is no fallback to the first verdict. Without a `verify.cascade` section, `high` is `invalid-request`.

### Status

The first rule that matches:

1. `contradicted` if any sentence is contradicted;
2. `uncertain` if no sentence is checkable, or every checkable sentence is `uncertain`;
3. `supported` if every checkable sentence is supported;
4. `unsupported` if no checkable sentence is supported or partial;
5. `partial` otherwise.

A checkable sentence has neither `not_checkable` nor `unsupported_language`. One unsupported and one uncertain sentence give `unsupported`; one supported and one uncertain give `partial`.

## Errors

RFC 7807 problem details. The CLI prints the same JSON on stderr.

| Type | HTTP | When |
| --- | --- | --- |
| `/problems/verify/invalid-request` | 400 | The body does not parse or breaks a rule above. The detail names the field, and in the CLI the line. |
| `/problems/verify/too-large` | 413 | Over a limit. |
| `/problems/verify/model-unavailable` | 503 | The configured verifier is not downloaded or does not load. The detail names `lumen pull <id>`. Nothing is downloaded. |
| `/problems/verify/backend-unavailable` | 503 | `high` only: the cascade backend is not downloaded. The detail names `lumen pull <id>`. |
| `/problems/verify/does-not-fit` | 503 | `high` only: the cascade backend needs more free memory than there is. The detail gives the need and the free MB. |
| `/problems/verify/backend-failed` | 503, CLI exit 6 | The verifier is loaded and failed on a sentence, or returned a score that is not a number. No report is written. |
| `/problems/verify/busy` | 503 | Two checks are already running on the server; `Retry-After: 1`. |
| `/problems/verify/certificate-stale` | 409 | The request asks for an assurance preset other than the certified one. |
| `/problems/verify/certificate-refused` | 409, CLI exit 5 | The certificate does not load, is not certifiable, or does not match the running verifier, backend, calibration or settings. The server refuses to start instead. |

## Changes from the interface draft

- `strict` mode is removed; it returns `invalid-request` and comes back later as its own mode.
- `verifier.uncertain_margin` and `verified_text` are added.
- `uncertain` is a possible `status`, and the status rules are fixed as above. Rule 4 says "no checkable sentence is supported or partial" instead of "none is supported".
- Unknown fields are rejected.
- `question` is used as the engine uses it, so the standalone and engine verdicts agree. The draft said it had no effect.
- `verify/busy` is added.
- `options.assurance` with the `exact` preset, `verifier.assurance` and the `not_verbatim` and `context_*` reasons are added, appended after `negation_mismatch` in the reason order. A `standard` report is unchanged.
- The typed guards run after the score on every `supported` or `partial` sentence and turn it `contradicted` when the evidence gives a different value in the same context. Six kinds exist (numbers, units, dates, versions, identifiers, entities); each ships only after it passes its pre-registered check set. The number guard has (`docs/prereg/2026-11-23-better-signals.md` §1), and so has the unit guard (`docs/prereg/2026-12-08-grounding-s4-guards.md`). The others are built and tested but off. The reason codes add `unit_mismatch`, `date_mismatch`, `version_mismatch` and `identifier_mismatch` after `negation_mismatch` in the reason order and reuse `number_mismatch` and `entity_mismatch`. They score no new pairs. `--glossary <file>` loads a TSV of `alias<TAB>canonical` names the guards treat as equal.
- `options.assurance: "high"`, `verifier.escalation`, `sentences[].backend` and the `backend-unavailable` and `does-not-fit` problems are added. All are absent or unused for `standard` and `exact`, so those reports keep their bytes.
