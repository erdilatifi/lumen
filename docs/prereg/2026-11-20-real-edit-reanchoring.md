# Pre-registration: re-anchoring on real revisions

- Date: 2026-11-20
- Status: registered before the revision corpus is built and before any method is run on it.
- Analysis code: `lumen-lab revisions` (corpus and spans), `lumen lab remap` (Lumen's methods), `lumen-lab revision-bench` (baselines, sheet, analysis). Written and tested on synthetic inputs before the run.
- Deviations: logged at the end of this file, dated, with the reason. Nothing above the deviations section changes after this commit.

## Why

The README states that gold spans are re-anchored correctly 96.4–100% of the time after edits (`benchmarks/results/m14-survival.md`). The edits were six synthetic kinds applied to dev spans: typo, insert, reflow, quote change, move and delete. Real revisions mix these, rewrite whole paragraphs, split and merge files, and repeat boilerplate. Nobody has measured how often Lumen anchors a span to the wrong place after a real edit, which is the failure that matters most: a citation that points confidently at the wrong text is worse than one marked stale.

## Questions

1. **Primary.** After a real revision, how often does Lumen's default re-anchoring (`both`: diff first, anchor as fallback) land a span in the wrong place, including landing a span whose text was deleted? This is the false-anchor rate.
2. How often does each method mark as stale a span whose evidence is still there (false stale), and how often does it land a span whose evidence was deleted (stale miss)?
3. Per output category of each method, how often is the output right (precision), and per true outcome class, how often is it handled right (recall)?
4. How do Lumen's three methods compare with a diff-match-patch baseline and an exact-match baseline?
5. Does the 96.4–100% figure survive on real revisions?

## Corpus

Public documents with real revision history. Snapshots are frozen here; consecutive snapshots of one source form a revision pair (N, N+1).

| Source | Files | Snapshots (commit, date) |
| --- | --- | --- |
| rust-lang/book | `src/**/*.md` except `src/SUMMARY.md` | `a786ec4a2b602c3d8d3a0693711814b0a7d657a1` 2023-10-30; `44b246efd4044f6f3d6340745c40aaa93160e9b7` 2024-10-31; `f660f341887c8bbcd6c24fbfdf5d2a262f523965` 2025-10-27; `2771df165f092a4fbb9f46b5b2e7450f19010adb` 2026-10-28 |
| rust-lang/reference | `src/**/*.md` except `src/SUMMARY.md` | `8947db0c1ee35c2e7b608a258e58fd68e51069b3` 2023-10-30; `604e6826fa0169aab03f60c4093f8c4fa32948fe` 2024-10-31; `e122eefff3fef362eb7e0c08fb7ffbf5f9461905` 2025-10-28; `bcd62f35e8bf480ec5b0fa569b6d12ea5924030c` 2026-11-10 |
| modelcontextprotocol/rust-sdk (rmcp) | the include list of `benchmarks/corpora.yaml` | `afb8a905e54b87c69e880f9377cfe8424aa6f13b` 2025-04-29; `04e0590652d029e2cdfadee6f4c7255280dfba0e` 2025-10-29; `fffe138ec424e2e9e21781c7b3878405994a6082` 2026-04-23; `c644b75aafa0a437e5d814b5672d82ed6b4899ca` 2026-11-13 |
| rust-lang/rust release notes | `RELEASES.md` | tags `1.90.0`, `1.95.0`, `1.100.0` |

Eleven pairs: three per repository, two of release notes. The last snapshot of each repository is the pin the benchmarks already use. Snapshots are a year apart (six months for rmcp, five releases for the notes), so a pair holds many real edits; a citation that lives a year is the case to measure. Release notes come from `raw.githubusercontent.com` at the tag; their SHA-256 is recorded with the corpus. Repository files come from the commits above.

Text is normalised as ingest does: CRLF becomes LF and invisible characters are removed (`lumen_core::text::normalize`, conformance-tested below).

A file of N with no file at the same path in N+1 is matched to the N+1 file, of those not present in N, with the highest Jaccard similarity of their sets of non-blank lines, when that is at least 0.5. The count of renames found is reported.

## Spans

Citation units are sampled from the N side of each pair:

- **blocks**: text between blank lines, 40 to 1,500 code points;
- **sentences**: inside blocks that are not fenced code, split after `.`, `!` or `?` followed by whitespace, 30 to 400 code points.

Per pair, 150 blocks and 150 sentences are drawn uniformly without replacement over all units of all files, seed 20261120 (fewer when a pair has fewer). About 3,300 spans.

## Truth and strata

Every span gets a stratum from its pair alone, before any method is run.

| Stratum | Definition | Truth |
| --- | --- | --- |
| T0 | file identical in N+1 | constructed: same offsets, class exact |
| T1 | file changed; the span text occurs exactly once in the N file and exactly once in the N+1 file | constructed: that occurrence; class exact if the offsets are equal, moved otherwise |
| T2 | the span text occurs in the N+1 file, but not exactly once in both files | human |
| T3 | the span text does not occur in the N+1 file | human |
| T4 | no N+1 file, at the same path or by rename | not scored: every method has nothing to search; count reported |

Human sample: all of T3 up to 200, all of T2 up to 40, and 40 of T1 to check the constructed truth, each drawn at random with seed 20261120 when the stratum is larger. About 280 items.

For each item the reviewer sees the span with 200 code points of context in N, the N+1 file around every candidate landing, and the candidates of all five methods, deduplicated, shuffled and lettered, with no method names. The reviewer records:

- `class`: `exact`, `moved`, `edited` or `deleted` (the evidence is no longer in this document);
- `accept`: every candidate letter that marks where the evidence now is (several may);
- `quote`: when no candidate is acceptable and the class is not `deleted`, the N+1 text where the evidence now is.

A candidate is correct on a human item when it is accepted, or when its Jaccard overlap in code points with the quoted location is at least 0.5. Reviewer: the owner. If a second person is available, 20% of items, seeded, are labelled twice and Cohen's κ on `class` is reported. Until labels exist, T2 and T3 results are not reported and no population estimate is given.

## Methods

All methods see only the N text, the span offsets and the N+1 text of the same document.

| Method | What it is |
| --- | --- |
| `anchor` | Lumen: quote with 48 code points of context; exact match chosen by context, else fuzzy between prefix and suffix, else stale |
| `diff` | Lumen: line diff, then character diff in changed hunks; stale when less than half the span survives |
| `both` | Lumen default: `diff`, and `anchor` only where the diff marks the span stale and the anchor's landing is new text |
| `exact` | baseline: first occurrence of the span text in N+1, else stale |
| `dmp` | baseline: Python `diff-match-patch`, `diff_main` with a 5 s timeout and `diff_xIndex` to map both ends; stale when more than half of the span's code points are deleted |

Lumen's methods run as in this commit, after two fixes found while writing the conformance suite and made before the run: the fuzzy length limit counted bytes, not code points, and among exact matches with equal context the last was chosen instead of the earliest. The pre-fix version is not run.

Output categories: `anchor` gives exact, context (an exact match chosen among two or more), fuzzy or stale; `diff` and `both` give exact, moved, changed or stale; `exact` gives exact, moved or stale; `dmp` gives exact (same offsets, same text), moved (same text), changed or stale.

## Measures

For each method and item, the output is a landing (a span in N+1) or stale.

- **Correct landing**: on T0 and T1, Jaccard overlap with the truth span of at least 0.5; on human items, as defined above. The share of landings equal to the truth span is reported beside it.
- **False anchor**: a landing that is not correct, including any landing when the truth is deleted. Rate over all scored items.
- **Stale miss**: a landing when the truth is deleted. Rate over items whose truth is deleted.
- **False stale**: stale when the evidence is still there. Rate over items whose truth is not deleted.
- **Precision** of each output category: correct outputs over outputs in that category; a stale output is correct when the truth is deleted.
- **Recall** of each true class (exact, moved, edited, deleted): items of that class handled correctly over items of that class.

Rates are given per stratum with Wilson 95% intervals and denominators. The population estimate weights each stratum by its share of all scored spans; its interval is a stratified bootstrap of 10,000 resamples, seed 20261120. Results are also split by source and by unit kind. Failure examples: every false anchor of `both` on T0 and T1, and up to 20 on human items, are listed with the N and N+1 text.

## Decision rules

- **Acceptable**: the false-anchor rate of `both`, population-weighted, has a point estimate of at most 1% and an upper 95% bound of at most 3%. The threshold is set here because a wrong citation misleads silently; a stale one is visible and can be fixed.
- `both` against each other method on false anchors: exact McNemar test on the items scored for both, Holm-corrected over the four comparisons.
- The README re-anchoring claim is replaced by what this measures. "96.4–100%" stays only as a constructed-edit result, labelled so, or is removed if this run contradicts it.

## Offset unit and conformance

Offsets stay Unicode code points into the normalised text (ADR 0003), with no Unicode normalisation: NFC and NFD forms of the same text are different text, and a change between them is an edit. A conformance suite of JSON test vectors (`conformance/vectors.json`) covers normalisation, slicing (with UTF-8 byte and UTF-16 offsets for each span) and `anchor` re-anchoring, with emoji, ZWJ sequences, combining characters, CRLF, NFC and NFD, tabs, zero-width characters and repeated text. The Rust core, a Python port in `lumen_lab` and an independent JavaScript implementation must all pass it unchanged. The diff method is not part of the suite; it is tested in Rust only.

## Variants

Five methods, all reported. No method or parameter is changed after the run; a change would be a new pre-registration.

## Power

With about 1,000 constructed items and no false anchors, the upper 95% bound is about 0.4%. With 200 human items in T3, a 1% rate gives a Wilson interval of about [0.3%, 3.6%] within that stratum, so the human sample can detect a stratum that misses the threshold but cannot by itself confirm one well under it.

## What could make the results wrong

- One reviewer, the owner, who wrote none of the methods but knows the system. Candidates are unlabelled and shuffled.
- T1's truth assumes a unique exact occurrence is the same evidence. The 40 checked T1 items test this.
- Snapshots a year apart merge many commits into one edit; shorter gaps would show fewer large rewrites. The result describes year-long citations, not commit-by-commit tracking.
- Only English technical prose, Rust code and release notes.
- A document's evidence that moved to another file counts as deleted for these methods, which only search the same document.

## Deviations

### 2026-11-20: `remap` fixed after the constructed-strata run

- What: the first run at commit 28b5aac gave `both` 2 false anchors in 2,096 T1 spans (`benchmarks/results/m24-real-edit-reanchoring-prereg-code.md`). Both are rmcp code blocks whose closing lines (`}` runs) repeat nearby. The line diff aligned the repeats to a later copy, returned `Changed` over a widened range, and `both` kept that landing because the diff did not say stale.
- Fix: `lumen_core::remap` now looks for the span's verbatim text inside a `Changed` range and lands on it when found (`Exact` or `Moved`). This is the production re-anchoring path used by the server, so the fix ships, with a regression test.
- Effect on the analysis: only `both` changes (`diff` is the raw diff map and is untouched). The fixed `both` on T0 and T1 is post-hoc, because the fix was written after seeing those strata. Both runs are kept and reported. T2 and T3 had no labels and were not inspected, so they stay a clean test of the fixed code; the human sheet is generated from the fixed code, so its candidate landings include the fixed `both`.
- Also changed: snapshot blobs are fetched in one bulk request instead of one lazy fetch per blob. Data is unchanged; the snapshot hashes in `manifest.json` are identical.

### 2026-11-20: the double-labelled 20% is labelled twice by the owner

- What: no second person is available, so the owner labels the seeded 20% a second time in `labels-r2.csv`. The second pass starts at least 7 days after the first pass ends, and `labels.csv` is not opened during it.
- Effect on the analysis: κ on `class` is reported as intra-rater (test–retest) agreement, not inter-rater. Every T2/T3 number is tagged "one labeller". Disagreements between the owner's two passes are resolved by the owner with both revisions open, and recorded as `self`. Inter-rater reliability stays unknown.
