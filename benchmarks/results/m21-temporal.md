# M21 temporal: dated releases that supersede each other

Corpus: 61 rmcp releases (0.2.0, 2025-07-02, to 3.10.0, 2026-11-12) parsed from the rmcp CHANGELOG. Each release is one document with `valid_from`, `valid_until` (the next release day) and `supersedes` (the previous release). Built by `lumen-lab temporal`; raw rows in `benchmarks/temporal/`.

Questions, k = 5, lite profile:

- named: "What changed in rmcp 3.9.0?" The gold is the named release; the question time is its release day.
- dated: "What changed in the latest rmcp release as of 2025-11-04?" The date is the midpoint of the release's window; the gold is the release valid then.

Stale@k is the share of the top k hits that are not the release valid at the question time. Rows with no hits count as missing, not as zero.

## Before the fix

| Questions | Temporal | n | Recall@1 | Recall@5 | Stale@1 | Stale@5 | Mean hits |
| --- | --- | --- | --- | --- | --- | --- | --- |
| named | on | 61 | 55.7% | 55.7% | 43.1% | 74.1% | 3.0 |
| named | off | 61 | 24.6% | 55.7% | 77.0% | 88.5% | 5.0 |
| dated | on | 58 | 27.6% | 27.6% | 72.4% | 90.6% | 3.5 |
| dated | off | 58 | 5.2% | 27.6% | 94.8% | 94.1% | 5.0 |

Not-yet-valid documents were dropped after the fused list had been cut to `fused_k`. Releases that did not exist yet filled the candidate list and were then removed, so the valid release never got in. With temporal on, named questions averaged 3.0 hits and 3 questions got none.

## After the fix

Not-yet-valid documents are now dropped from the full fused list, before it is cut to `fused_k` (`crates/lumen-server/src/retrieve.rs`; regression test `documents_not_yet_valid_do_not_crowd_out_the_valid_one`).

| Questions | Temporal | n | Recall@1 | Recall@5 | Stale@1 | Stale@5 | Mean hits |
| --- | --- | --- | --- | --- | --- | --- | --- |
| named | on | 61 | 62.3% | 63.9% | 36.1% | 84.9% | 5.0 |
| named | off | 61 | 24.6% | 55.7% | 77.0% | 88.5% | 5.0 |
| dated | on | 58 | 44.8% | 44.8% | 55.2% | 89.7% | 5.0 |
| dated | off | 58 | 5.2% | 27.6% | 94.8% | 94.1% | 5.0 |

- Temporal on vs off, recall@1: +37.7 points on named questions and +39.6 on dated ones. Stale@1 drops by 40.9 and 39.6 points.
- Stale@5 stays high by design. Superseded releases are demoted, not removed, so they fill ranks 2 to 5 once the valid release is first.
- On dated questions, recall@1 equals recall@5. The question has no content words, so the valid release reaches the candidate list only through lexical or dense similarity to "latest rmcp release". Time can reorder and filter candidates, but it cannot find a document that retrieval did not return. The remaining misses are that case.

## As-of replay of one evolving page

One `LATEST.md` page was rewritten and re-ingested 61 times, once per release, recording each ingest time. The query "What changed in the latest rmcp release?" was asked with `as_of` set to each recorded time, plus once with no `as_of`.

- 62 of 62 answers showed the release that was current at that time.
- Before and after the fix: 62 of 62.
