# Pre-registration: citation rot audit

- Date: 2026-11-20
- Status: registered before the audit command exists and before it is run on any data.
- Analysis code: `lumen-lab audit-citations` (the audit and its `--validate` mode), written and tested on synthetic inputs before the run.
- Deviations: logged at the end of this file, dated, with the reason. Nothing above the deviations section changes after this commit.

## Why

A citation that quotes a document stops matching it when the document changes. Lumen re-anchors its own spans (M24), but a team that keeps citations outside Lumen, in notes, reports or annotation tools, has no way to check them in bulk. `audit-citations` reads citations in the W3C Web Annotation format and says, for each one, whether its quote is still where it says, has moved, has changed, is gone, or points at a missing file. It is offline, needs no server and no model, and exits non-zero when any citation is not intact, so it can run in CI.

## No model at any step

No LLM, NLI model or other learned model is used to produce inputs, to decide verdicts or to judge results. Verdicts come from text normalisation and exact or fuzzy matching only, so they are deterministic and nothing leaves the machine. The validation data are spans sampled from real public revisions (M24), not text written by a model. Strata whose truth needs judgement (T2, T3) wait for human labels; a model judge is not used in their place.

## Input

One JSON object per line, a W3C Web Annotation with:

- `id`: any string;
- `target.source`: a file path, relative to `--root` (default: the working directory) or absolute;
- `target.selector`: a list holding a `TextQuoteSelector` (`exact`, optional `prefix` and `suffix`) and a `TextPositionSelector` (`start`, `end`).

Offsets are Unicode code points into the normalised text: CRLF becomes LF and invisible characters are removed, as `lumen_lab.anchor.normalize` does (ADR 0003; conformance-tested against the Rust core). A record without both selectors, or with an empty `exact`, is an input error: the command exits with status 2 and audits nothing.

## Verdicts

Each citation gets exactly one verdict, tried in this order:

| Verdict | Rule |
| --- | --- |
| `missing` | the source file does not exist |
| `intact` | the normalised text at `[start, end)` equals `exact` |
| `moved` | `exact` occurs verbatim elsewhere; among several occurrences the one whose surrounding text matches `prefix` and `suffix` longest is chosen (`anchor.reanchor`, earliest on ties). New offsets are reported, with `repeated` set when `exact` occurs more than once |
| `changed` | no verbatim occurrence, but the last 24 code points of `prefix` and the first 24 of `suffix` are found with at most `2·len(exact) + 64` code points between them (`anchor.reanchor`, fuzzy). The text between them is reported as a proposed relocation that needs review, never as a fix |
| `lost` | none of the above |

`intact` and `moved` also carry `context_changed`: true when the text immediately before the landing does not end with `prefix` or the text after it does not start with `suffix`.

The command writes a JSON report and a markdown report and exits 0 when every citation is `intact`, 1 otherwise.

## Validation

`--validate data/revisions` builds citations from the M24 spans (`spans.jsonl`, `pairs.jsonl`, 11 revision pairs from pinned public history, seed 20261120, 3,300 spans): the quote is the span text in revision N, `prefix` and `suffix` are the 48 code points around it in N (`anchor.capture`), the offsets are its offsets in N. The N+1 file of each span is written to a temporary folder and the audit runs on those files through the same code path as a user's run.

Renames: M24 matched 27 files across a pair by line overlap. The harness points a citation on a renamed file at its N+1 path, as a citation store that follows renames would; the audit itself does not detect renames, and on a renamed file without that mapping it reports `missing`. The number of validation citations on renamed files is reported.

Expected verdicts, all constructed from the revision pair:

| Stratum | Expected |
| --- | --- |
| T0, file identical | `intact` at the stored offsets |
| T1, truth class `exact` | `intact` |
| T1, truth class `moved` | `moved`, at the truth span, `repeated` false |
| T4, no N+1 file | `missing` |
| T2, T3 | counted by verdict only; their truth needs human labels (M24 sheet) |

**Target: 100% agreement on T0, T1 and T4.** Every disagreement is listed as a failure with the span id, expected and observed verdict, and is then either fixed in the code (a deviation, with a regression test, and the run repeated) or explained with a test showing the expected verdict is wrong for that span. Agreement is reported per stratum with Wilson 95% intervals and denominators.

## Descriptive measures

- Rot rate per source (rust-book, rust-reference, rmcp, rust-releases): citations whose verdict is not `intact`, over all citations of that source, Wilson 95%. This describes year-apart revisions of these four sources with uniformly sampled blocks and sentences; it is not a rate for citations people actually make.
- Verdict counts per stratum, per source and per unit kind (block, sentence), and the share of `intact` and `moved` citations with `context_changed`.

No hypothesis is tested, so no multiple-comparison correction applies. All numbers are tagged constructed (T0, T1, T4) or descriptive counts (T2, T3).

## What could make the results wrong

- The validation citations are sampled spans, not quotes chosen by a person or by Lumen's answers; real citations are likely shorter and more often sentences.
- T0, T1 and T4 are easy by construction: the quote survives verbatim and once, or the file is gone. 100% there shows the tool does not break easy cases. Whether `changed` and `lost` are right on rewritten text (T3), and whether `moved` picks the right copy of repeated text (T2), needs the human labels.
- `changed` is a proposal. Its precision is unknown until T3 is labelled.
- Renames are supplied by the harness, so the validation does not test rename detection; the tool has none.
- Only English technical prose, Rust code and release notes.

## Prior art

No novelty is claimed. Content drift in cited web resources was measured by Jones, Van de Sompel et al. (2016, PLOS ONE 11(12): e0167475) and reference rot in scholarly articles by Klein et al. (2014, "Scholarly Context Not Found", PLOS ONE 9(12): e115253). Aturban et al. (2015, arXiv:1512.06195) measured Hypothesis annotations orphaned by page changes. Hypothesis re-attaches annotations with fuzzy anchoring on quote, prefix and suffix, and the W3C Web Annotation Data Model defines the `TextQuoteSelector` and `TextPositionSelector` used here as input.

## Deviations
