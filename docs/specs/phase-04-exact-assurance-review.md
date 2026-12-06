# Phase 4 spec review: Goldfish passes

Each pass gave the current draft of `phase-04-exact-assurance.md` to a reviewer that saw only the spec and the repository, never this conversation. The reviewer scored the draft from 0 to 10 and wrote each finding as issue, why, scenario and change. The spec was revised after each pass.

| Pass | Draft reviewed | Score |
| --- | --- | --- |
| 1 | 1 | 4 |
| 2 | 2 | 5 |
| 3 | 3 | 6 |

## Pass 1

| # | Issue | Resolution in draft 2 |
| --- | --- | --- |
| 1 | Cue tables sat in the spec while the prereg was meant to precede any rule; constructed errors could mirror the cues. | Cue lists removed from the spec. They are written after the prereg, on the dev part only, and frozen in one commit. The rule author reads no natural text and no constructed test item before the measurement. |
| 2 | T10 could be met vacuously and was underpowered; the pooled number mixed a balanced set with a natural sample. | Registered decision rule (§4.7): a half is conclusive at 100 or more released items; met, missed or inconclusive; the CP bound is the headline; a 50% clean-release utility floor on the constructed half; the pooled count is labelled as not a population rate; a registered secondary over all released fit sentences with a group cluster bootstrap. |
| 3 | Only the first occurrence in the first passage was judged. | Every boundary-valid occurrence in every searched passage is judged; one held occurrence holds the sentence; reasons are united. |
| 4 | Truncation of a passage sentence was the main error route and the rules were cue-only. | New structural rule `context_partial`: the lead and tail must hold no word character, so only a whole passage sentence can release. |
| 5 | Hard-wrapped text defeated the lead; entity and scope rules ignored the heading and introducer. | Canonical form keeps paragraph breaks (`\n\n`); a single break is a soft break read as a space for windowing; the introducer fires `context_scope` and its capitalised or number tokens fire `context_entity`; the heading feeds entity, scope and negation. |
| 6 | Overlapping occurrences could diverge between Rust and Python. | The search is overlapping, restarting one code point after each start, with a shared fixture. |
| 7 | Lowercasing, `\d`, number tokens, edge direction, the whitespace set and the token definition were under-specified. | ASCII-only lowercase; years and versions use ASCII digits on whole tokens; the edge tests name their direction; `WS` is listed and used by `strip_citations`; tokens strip edge punctuation; the floor counts tokens with a word character, defined without `is_alphanumeric` or `isalnum`. |
| 8 | The re-checker claimed more than it checked; caller spans could cut off context. | `answer_sentences` is rejected in exact mode; the re-checker checks that spans tile the answer and lists what it does not recheck (§4.8). |
| 9 | The item and request unit was undefined; the Python splitter could pick a sentence Rust does not produce. | Every item runs as the full answer; it maps to the report sentence by span equality; mismatches are dropped and counted per half. |
| 10 | Case folding in the search let entity differences match. | Any case difference in an occurrence fires `context_entity` (C7 explains why the search still folds). |
| 11 | Constructed validity, isolation, the 300 floor, the grouping key and the RAGTruth label types were thin. | Agents run tool-free and see only the definition and schema; 300 is a post-drop floor met before the prereg; grouping by `reference.groups`; all four RAGTruth label types count; a 40-item human spot check is an owner item with a registered draw. |
| 12 | Coverage denominators were undefined. | Denominator: answers with at least one checkable sentence; exclusions and raw counts reported. |
| 13 | Old-versus-new tests and the compatibility claim were partly wrong. | Tests rewritten with a capitalised passage under `standard`, a direct `find_all` unit test for `5.5`, explicit CLI and server expectations; `verifier.assurance` is skipped for `standard`, so its bytes stay. The answer's own retraction is covered by `context_negation`; the score of 1 on held sentences is justified in §4.4. |

## Pass 2

| # | Issue | Resolution in draft 3 |
| --- | --- | --- |
| 1 | "Conclusive" at 100 released items could not be reached with 100 clean items and a 50% utility floor. | A half is conclusive at 50 released items; the floor and the threshold are now consistent. |
| 2 | "Met" on a point estimate with a weak bound invited "at most 1%" claims. | Registered wording: every report states count, point estimate and CP bound together; "at most 1%" only when the bound itself is at most 1%. |
| 3 | The §9.1 test claimed old `Quoted` releases "Critics say The limit is 5.", which it does not. | The test passage is "Critics say: The limit is 5.", which old `locate` accepts; the exact assertion is `context_partial`, a structural rule. |
| 4 | Passage truncation at the passage edge looked like a whole sentence. | `context_partial` also fires when the quote sentence starts the passage with a lowercase letter or ends it without a sentence end; a capitalised cut start is a listed known miss. |
| 5 | Trim hid the answer's own `?` and quotation marks. | The trimmed characters are the answer edge: `?` fires `context_condition`, `"` fires `context_attribution`. |
| 6 | Answer-side context was checked only forward. | The previous answer sentence feeds the attribution, condition and negation cues, and a previous answer sentence ending with `:` fires `context_scope`. |
| 7 | Overlapping search and per-occurrence windows were unbounded. | At most 16 occurrences per sentence; a 17th stops the search and holds the sentence with the new reason `context_repeated`; passage sentences are computed once per passage. |
| 8 | The natural half used the Python splitter while Rust used UAX #29. | Exact mode uses one splitter, specified in §4.4 and shared by fixture; the re-checker now rechecks the splitter; a span mismatch is a parity failure. |
| 9 | A percentile cluster bootstrap gives a bound of 0 at zero events. | The secondary is a group-level rate with a CP bound; the sentence-level rate is descriptive only. |
| 10 | The constructed half is circular. | The spec states the constructed T10 is a regression bound on model-phrased errors; the natural half carries the real-data claim, and its bias toward "met" is stated. |
| 11 | Citation grammar, cue semantics, cue placement and `mode` were unspecified. | Citation and list-mark grammar written out; cue lists in one `configs/exact-cues.json` read by both sides; contiguous token-sequence matching and the `'` suffix rule; each list assigned to its rule; `mode` is echoed and has no effect. |
| 12 | Non-ASCII symbols count as word characters. | Accepted and documented as an over-fire that lowers coverage, not safety. |
| 13 | Retrieval-mismatch entity errors without a heading are not caught. | Listed as a known gap in §10; it falls under the §4.5 definition, so T10 measures it. |

## Pass 3

| # | Issue | Resolution in draft 4 |
| --- | --- | --- |
| 1 | The answer splitter made tag-only pieces (`[S1]`) and list marks (`1.`) their own sentences. | A tag-only piece joins the piece before it, a list-mark piece the piece after it; answer neighbours skip pieces with no token; fixture cases added. |
| 2 | Previous and next windows stopped at paragraph breaks, so a retraction in the next paragraph was missed. | Previous and next are the nearest passage sentences in any paragraph; the introducer stays colon-ended. |
| 3 | Abbreviations ended sentences early in passage and answer. | A `.` after a single capital, a shared abbreviation, or before a lowercase letter or digit does not end a sentence, in both splitters; the list is in the fixture. |
| 4 | The citation contract was wrong: citations come from `request.citations`, and `prepare` uses the standard splitter and rejects `strict`. | Citations only from `request.citations`, indexed by the exact splitter, which `prepare` takes as an argument; `mode` keeps its validation, is echoed and has no effect; the error text no longer names Phase 4. |
| 5 | "Met" on a point estimate was not a confirmation and the rule had no class for it. | Four classes: confirmed (u ≤ 1%), within target not confirmed, missed, inconclusive; the 299-released requirement is registered. |
| 6 | The constructed T10 depends on the 50% prevalence the set was built with. | The constructed primary is the miss rate with a CP bound; T10 is reported as prevalence-dependent; the set is called taxonomy-matched. |
| 7 | The natural half may hold almost no labelled errors, making T10 vacuous. | Conclusive only with at least 5 labelled errors among candidates, else "uninformative"; the base rate is in the headline; the human spot check is the confirmatory evidence. |
| 8 | Drops could bias the utility floor and had no cap; dev was counted toward 300. | Dropped clean items count as held; a 10% drop cap; drops counted per label; dev excluded from the 300. |
| 9 | §9.1 tests were not differential and mixed guards with new behaviour. | Differential tests under both presets; guards listed apart as "must still pass". |
| 10 | Several details disagreed: entity tokens, list marks in the lead, R5 wording, the Python answer splitter's breaks, evidence fields, repeated evidence. | Each fixed in the spec: raw pieces compared lowercased, list mark excluded from the lead, "cover every word character", all line breaks, evidence fields defined, 16 entries with `context_repeated`. |
| 11 | Parity failures could inflate releases. | An item is released only when both implementations release it; parity failures are listed beside T10. |
| 12 | Rule code could change between freeze and measurement. | `exact-measure` records HEAD and refuses dirty exact paths; results name the freeze commit. |

Pass 3 was the last pass; draft 4 is final.
