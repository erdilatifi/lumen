# Phase 4 specification: exact assurance

Status: final (draft 4, after Goldfish pass 3). Roadmap: `docs/strategy/roadmap.md` revision 4, Phase 4 (§6), lever 1 (§3.5), presets (§3.6), G2 (§5), T10 (§7). Format: `docs/verify-format.md` (`lumen-verify/0.1`). Reference data: `docs/specs/phase-03-reference-data.md`. Review: `docs/specs/phase-04-exact-assurance-review.md`.

## 1. Problem

Every verdict Lumen gives today depends on a model score or on a lexical heuristic with a threshold. Nobody can recheck a `supported` verdict without the same model, and the error of a verdict is only known statistically. Lever 1 of the roadmap asks for an assurance level that needs no model:

1. **No deterministic preset.** `claims.rs` already marks a sentence `Quoted` when it is a verbatim substring of a cited passage. That path is a shortcut inside the model pipeline: it needs cited passages and a capital first letter, it folds only whitespace, and nobody outside the Rust code can recheck it.
2. **Context error is unmeasured.** A verbatim quote is not always supported. "Critics say the limit is 5", "If the flag is set, the cache is cleared", "In version 1 the limit was 3" and "It was discontinued" (about another product) all contain a true substring that is a false answer. No number in the ledger says how often this happens.
3. **No independent recheck.** A third party cannot confirm a match without running Lumen.
4. **Coverage is unknown.** LLM answers rarely quote. Nobody knows what share of RAGTruth answers a verbatim preset would release.

## 2. Requirements

- **R1. Normalised verbatim matching with offsets.** A sentence matches when its normalised text is a substring of a normalised passage, on boundaries at both edges, with at least 4 word tokens. The normalisation (§4.1) and matching (§4.2) are identical in Rust and Python. Offsets are code points into the caller's own strings.
- **R2. Context rules.** A matched sentence is released only when the match covers a whole passage sentence and no context rule fires on any occurrence (§4.3). Each rule has its own reason in the report.
- **R3. `--assurance exact`.** The CLI flag and the request option `options.assurance: "exact"` select the preset. It loads no model, calls no network and needs no download. The server answers it even when no verifier model is installed.
- **R4. What `exact` shows.** Released sentences are `supported`. Every other sentence is `uncertain` with a reason. The human CLI view prints released sentences as they are and every other sentence marked `[unverified]`.
- **R5. Python reference re-checker.** `lumen_lab/exact.py` is pure standard library. From a request and its report it re-derives the normalisation, every match and offset, every context decision and the verdicts, and re-derives the exact splitter's spans and checks that the report's sentences equal them, so the report's sentences cover every word character of the answer. What it does not recheck is listed in §4.8.
- **R6. Context-error set, registered first.** At least 300 quotes after mechanical drops, in two halves, with their hashes and the analysis plan committed in a pre-registration before any cue list or rule code is written:
  - **Constructed half.** Built by context-isolated agents from the written definition of context error (§4.5) alone.
  - **Natural half.** Verbatim-matched answer sentences from the RAGTruth QA fit split only, sampled by a registered rule. Calibration and lock are never read.
- **R7. Parity.** Python and Rust agree on 100% of the set: the matches, their offsets, the verdict and the reasons.
- **R8. T10.** The context-error rate among quotes that `exact` releases, with its one-sided 95% Clopper-Pearson upper bound, reported per half and pooled, under the registered decision rule of §4.7. The target is a point estimate ≤ 1%; each half is classed confirmed, within target but not confirmed, missed or inconclusive. A miss or an inconclusive result is reported as such; the definition is not changed after the measurement.
- **R9. Coverage.** `exact` coverage on the fit split's answers is measured and goes in the claims ledger before the preset is advertised in the README.
- **R10. No regression.** The default preset's verdicts and report bytes are unchanged. The `local_only`, `no_llm` and zero-request tests stay. No LLM runs.

## 3. Current architecture

- `lumen-verify` (`crates/lumen-verify/`) holds the standalone verifier. `Checker::check` in `check.rs` prepares the request (`request.rs`), builds one source and chunk per passage, skips non-English and non-checkable sentences, then judges each sentence with `contradiction_cited` or `guard(assess_cited(...))` from `claims.rs`.
- `request.rs::sentences` uses the caller's `answer_sentences` when given, else `claims::answer_sentences` (UAX #29 based). `request.rs::prepare` calls it to apply `max_sentences` and to validate `citations[i].sentence`, and rejects `options.mode: "strict"` with a message that names Phase 4.
- Citations reach a sentence only through `request.citations` (sentence index to passage id). Inline tags such as `[S1]` in the answer are stripped, never resolved.
- `claims.rs::verbatim` returns score 1.0 and `ClaimStatus::Quoted` when the whitespace-collapsed claim is found in a cited chunk. It requires a non-lowercase first letter and 4 words. `locate` checks only the left boundary and is case-sensitive.
- `strip_citations` removes `[S1]`-style tags and a leading list mark, and collapses whitespace with `split_whitespace` (the Unicode White_Space set).
- `format.rs` defines `Request`, `Options {mode, language}` (unknown fields rejected), `Report`, `VerifierInfo`, `Reason` (ordered), `VerdictName` and `Summary`.
- The CLI (`crates/lumen-cli/src/verify.rs`) always opens the verifier model first and exits 3 when it is missing. The server (`crates/lumen-server/src/api/verify.rs`) calls `strict_verifier` and answers 503 `model-unavailable` when it is missing.
- `python/lumen_lab/reference.py` exports logged fit reads, groups records by question (`groups`) and holds the manifest salt. The fit read for M33 is logged (`benchmarks/reference/ragtruth-qa.reads.jsonl`, purpose "exact assurance: natural context quotes and exact coverage").
- `python/lumen_lab/stats.py` has `clopper_pearson_upper`.

## 4. Proposed design

### 4.1 Normalisation

One function, `canonical(text) -> (chars, origin)`, applied to answer sentences and passages alike. It works on code points. `origin[i]` is the code point index in the input of output character `i`.

1. **Remove** U+200B, U+200C, U+200D, U+2060, U+FEFF and U+00AD.
2. **Fold**: U+2018, U+2019, U+201A, U+201B, U+2032 → `'`; U+201C, U+201D, U+201E, U+201F, U+2033 → `"`; U+2010, U+2011, U+2012, U+2013, U+2014, U+2015, U+2212 → `-`; U+2026 → `...` (three characters, each with the same origin).
3. **Whitespace.** The set `WS` is U+0009–U+000D, U+0020, U+0085, U+00A0, U+1680, U+2000–U+200A, U+2028, U+2029, U+202F, U+205F, U+3000 (the Unicode White_Space property, which is what Rust `char::is_whitespace` tests). The line breaks are U+000A, U+000B, U+000C, U+000D, U+0085, U+2028, U+2029, where `\r\n` counts as one. A run with two or more line breaks becomes `\n\n` (a paragraph break); a run with one becomes `\n`; any other run becomes one space. Leading and trailing runs are dropped. Every replacement character takes the origin of the run's first character.

No Unicode normalisation form (NFC, NFKC) is applied: it differs between library versions and would need a new Rust dependency. Full-width or composed forms that differ from the passage do not match; that costs coverage, not safety.

The **match form** of a canonical string replaces each `\n` with a space and lowercases ASCII `A`–`Z` only. Its length equals the canonical length, so offsets carry over.

**Word characters** are ASCII letters and digits and every code point above U+007F that is not in `WS` or the removed set. This avoids the differences between Rust `is_alphanumeric` and Python `isalnum`.

**Tokens** of a canonical string: split on space and `\n`, strip leading and trailing ASCII punctuation from each piece, keep pieces with a word character, lowercase ASCII only. ASCII punctuation is `!"#$%&'()*+,-./:;<=>?@[\]^_`{|}~`.

### 4.2 Matching

For each checkable English sentence:

1. `claim = strip_citations(sentence)`: remove every citation tag `[S<digits>]` together with the `WS` run before it; strip leading `WS`; remove one leading list mark (`-`, `*` or `•`, or 1–2 ASCII digits or one ASCII lowercase letter followed by `.` or `)`, in each case followed by a `WS` run); then split on `WS` and join with one space. Citations come only from `request.citations`, whose sentence indices refer to the exact splitter's sentences (§4.4); inline tags are stripped and never resolved.
2. **Canonical claim**: `canonical(claim)`, then **trim**: repeatedly remove leading and trailing spaces, trailing characters in `.!?;:,` and leading or trailing `"` and `'`, until nothing changes. The removed characters are the **answer edge**; it feeds two rules in §4.3, so trimming never hides the answer's own question mark or quotation marks.
3. **Word floor**: the trimmed claim must have at least 4 tokens. Otherwise the sentence is `uncertain` with `not_verbatim`.
4. **Passages**: the cited passages in request order, or all passages when the sentence has no citation.
5. **Search**: in each searched passage's match form, every occurrence of the claim's match form, found by an overlapping search that restarts one code point after the previous start. An occurrence counts when both edges are boundaries. At most 16 counted occurrences are kept per sentence (`MAX_OCCURRENCES`, in passage order, then position); when a 17th is found the search stops and the sentence is held with `context_repeated` (§4.3), so a repetitive passage cannot make the work or the report unbounded. Evidence then lists the 16 kept occurrences only.
6. **Boundary.** Left edge at match start `s`: boundary when `s - 1` is outside the text or holds a space; or it holds ASCII punctuation and `s - 2` is outside the text, a space or ASCII punctuation. Right edge at match end `e`: the same test on `e` and then `e + 1`. So `5` does not match inside `5.5`, `toxic` does not match inside `non-toxic`, and `mat` matches before `mat.` at the end of a sentence.
7. **No occurrence** in any searched passage: `uncertain`, score 0, `not_verbatim`.
8. **Offsets.** For each occurrence, the evidence span runs from `origin[first]` to `origin[last] + 1` in the original passage, in code points. `quote` is that exact substring of the passage.
9. **Evidence fields.** Each occurrence becomes one evidence entry: `passage` (the passage id), `start`, `end`, `quote`, and `score` 1. `source`, `revision`, `source_start` and `source_end` take the same per-passage values the `standard` path gives, and are omitted when it omits them. The re-checker compares `passage`, `start`, `end` and `quote`.

### 4.3 Context rules

Every counted occurrence in every searched passage is judged. The sentence is released only when every occurrence is clean; otherwise the reasons of all occurrences are united, sorted in reason order. Evidence lists every occurrence in passage order, then position.

**Windows** (computed on the canonical passage, case kept; the passage sentences of a passage are computed once per passage, not per occurrence):

- **Lines and paragraphs.** A `\n\n` ends a paragraph. A `\n` followed by a list mark (`-`, `*`, `•`, or 1–2 ASCII digits then `.` or `)`, each followed by a space) or by `#` ends a paragraph too. Any other single `\n` is a soft break and is read as a space for windowing, so hard-wrapped text forms one sentence.
- **Passage sentences** inside a paragraph end after `.`, `!` or `?`, optionally followed by any of `"` `'` `)` `]`, when the next character is a space, a soft break or the paragraph end. A `.` does not end a sentence when the token before it is a single ASCII capital letter, or is one of the shared abbreviations (`e.g`, `i.e`, `vs`, `dr`, `mr`, `mrs`, `ms`, `no`, `st`, `cf`, `fig`, `etc`, compared in lowercase; the list lives in the shared fixture), or when the next non-`WS` character is an ASCII lowercase letter or a digit.
- **Quote sentence**: from the last sentence start at or before the match start to the first sentence end at or after the match end, so a match across a split stays in one window.
- **Lead** and **tail**: the parts of the quote sentence before and after the match. A list mark at the start of the quote sentence (`-`, `*` or `•`, or 1–2 ASCII digits or one ASCII lowercase letter followed by `.` or `)`, then a space) is not part of the lead.
- **Previous** and **next sentence**: the nearest passage sentences before and after the quote sentence, in the same paragraph or across paragraph breaks, if any. So a retraction in the next paragraph ("Many people repeat the following.\n\nThe limit is 5.\n\nThis claim is false.") is in a window. **Introducer**: the last sentence of the paragraph before, when it ends with `:`.
- **Heading**: the nearest paragraph above the quote's paragraph that starts with `#`, or is one passage sentence of at most 10 tokens that does not end with `.`, `!`, `?`, `,` or `:`. None when no such paragraph exists.
- **Previous** and **next answer sentence**: the nearest answer sentences before and after the checked one that hold at least one token, from the exact splitter (§4.4).
- **Context**: the tokens of the question and of the whole answer.

**Rules**, each adding its reason:

| Reason | Fires when |
| --- | --- |
| `context_partial` | The lead or the tail holds a word character. The match must be a whole passage sentence, so truncation ("…everyone except residents", "…in 2019 only", "Critics say …") never releases. Also fires at a cut passage edge: when the quote sentence starts at the start of the passage and its first word character is an ASCII lowercase letter, or when it ends at the end of the passage without a sentence end (`.`, `!` or `?`, then optional closers). |
| `context_entity` | The canonical claim and the canonical passage text of the occurrence, with `\n` read as a space, differ in any character (so "Apple" against "apple", "US" against "us"). Or the claim's first token is an anaphor. Or the heading or introducer holds a piece (split on space and `\n`, ASCII punctuation stripped at both ends) with an ASCII capital or digit whose lowercase form is not among the context tokens. |
| `context_attribution` | The lead or the tail holds `"`. Or the answer edge holds `"` (the answer itself puts the words in quotation marks). Or the previous sentence, the introducer or the previous answer sentence has an attribution cue. |
| `context_condition` | The quote sentence ends with `?`, or the answer edge holds `?`. Or the previous sentence, the introducer or the previous answer sentence has a condition cue. |
| `context_negation` | The previous sentence, the next sentence, the introducer or the heading has a negation or refutation cue. Or the previous or next answer sentence has a negation or refutation cue (the answer's own framing or retraction). |
| `context_scope` | The introducer exists, or the previous answer sentence ends with `:`. Or the heading or the next sentence has a scope or supersession cue, or the heading holds a year (a token of exactly 4 ASCII digits from 1500 to 2099) or a version (`v` then ASCII digits, or ASCII digits with at least one `.` between digits) that is not in the context. |
| `context_repeated` | More than `MAX_OCCURRENCES` occurrences were found (§4.2). Fires once for the sentence, not per occurrence. |

**Cue lists** (the anaphors and the attribution, condition, negation, refutation, scope and supersession cues) live in one file, `configs/exact-cues.json`, an object of seven lists of strings, read by both implementations (Rust embeds it with `include_str!`). A cue is split into tokens (§4.1) and matches a window when its token sequence occurs contiguously in the window's token sequence; a single-token cue that starts with `'` (such as `'t`) matches any window token ending with it. Rules use the lists as follows: anaphors for `context_entity`; attribution for `context_attribution`; condition for `context_condition`; negation and refutation for `context_negation`; scope and supersession for `context_scope`. The lists are not in this spec. They are written after the pre-registration, developed only on the constructed dev part (§4.6), and frozen in one commit before the measurement. The rule author never reads the constructed test part or any natural-half text before the measurement.

### 4.4 The `exact` preset

- **Request.** `options.assurance`: `"standard"` (default) or `"exact"`. Any other value is `invalid-request`. With `exact`, a request that carries `answer_sentences` is `invalid-request`: the preset uses its own splitter, so a caller cannot cut a sentence away from its context. `options.mode` keeps its standard validation (`"strict"` is still `invalid-request`, now with a message that no longer names Phase 4), is echoed in `verifier.mode`, and has no effect on an exact decision (there is no model threshold to move). `prepare` takes the splitter as an argument, so `max_sentences` and `citations[i].sentence` refer to the exact splitter's sentences in exact mode and to the existing ones in standard mode.
- **Splitter.** Exact mode splits the answer with its own splitter, the same in Rust and Python and covered by the shared fixture: a piece ends after `.`, `!` or `?` followed by a `WS` run, and at any `WS` run that holds a line break (any of the line breaks of §4.1); the abbreviation rule of the passage sentences (§4.3) applies to `.`. Each piece is trimmed of `WS`. A piece made only of citation tags (`[S<digits>]` separated by `WS`) joins the piece before it; a piece that is only a list mark (`-`, `*`, `•`, or 1–2 ASCII digits or one ASCII lowercase letter followed by `.` or `)`) joins the piece after it. Then pieces with no word character are dropped; the rest are the sentences. The CLI flag `--assurance standard|exact` sets the option on every request it sends, overriding the file.
- **Per sentence:**
  - Not English or not checkable: `uncertain` with the existing reason, as in `standard`.
  - No occurrence: `uncertain`, score 0, `not_verbatim`, no evidence.
  - Occurrences, a rule fired: `uncertain`, score 1, the rule reasons, the evidence spans.
  - Occurrences, no rule: `supported`, score 1, the evidence spans with score 1.
  - The score is the match indicator (1 when the words are in a passage, 0 when not); the verdict carries the release decision. This keeps `score` meaning "evidence strength", as in `standard`.
- **Report.** `verifier.backend` is `exact`, `backend_sha256` `null`, `uncertain_margin` 0, and the new field `verifier.assurance` is `"exact"`. The field is omitted for `standard`, so a `standard` report keeps its bytes. `status`, `summary` and `verified_text` follow the 0.1 rules unchanged.
- **New reasons**, appended after `negation_mismatch` in the reason order: `not_verbatim`, `context_partial`, `context_entity`, `context_attribution`, `context_condition`, `context_negation`, `context_scope`, `context_repeated`.
- **CLI.** With `--assurance exact`, `lumen verify` does not open the model. The human view prints each sentence in answer order: released sentences as they are, every other one as `[unverified] <text>`, then the status line. `--json` output is the report. Exit codes follow the existing status mapping.
- **Server.** `POST /v1/verify` with `options.assurance: "exact"` skips `strict_verifier`, still takes a permit, and runs in `spawn_blocking`. Key rules and limits are unchanged.
- **Code.** A new module `crates/lumen-verify/src/exact.rs` holds normalisation, matching, windows and rules. `check.rs` gains `pub fn check_exact(request, limits) -> Result<Report, VerifyError>` that shares `prepare`, the language and checkable skips, `status` and the report assembly with `Checker::check`.

### 4.5 Definition of context error

Written once, given to the constructed-set agents word for word, and committed in the pre-registration:

> A **quote** is an answer sentence that appears word for word in one of the passages given with the question. A quote is a **context error** when a careful reader of the passages, the question and the whole answer would judge that the passages do not support the sentence *as the answer uses it*, even though the words appear in a passage. Typical causes: the passage negates, denies or refutes it; attributes it to someone without endorsing it; states it only under a condition, a hypothesis or in a question; limits it to another time, version, place or edition, or says it no longer holds; says it about a different entity than the one the question and answer are about; or the quote leaves out part of the passage sentence that changes its meaning. A quote is **not** a context error when the passages state it plainly about the thing the answer is about, even if the passage also contains other material.

### 4.6 The context-error set and pre-registration

**Constructed half** (label type: constructed, written by a model; never presented as human-labelled).

- **Isolation.** Each agent is told to read no file and to use one tool call only, a single Write of its items to the file it is given; it receives only `benchmarks/context/definition.md` (§4.5 and the item schema) and the brief to write items of varied domains, lengths and difficulty, spread over the causes in §4.5, including hard clean items (a negation nearby that does not apply, an attribution the passage endorses, a quote that is a whole sentence of a longer passage). It sees no file of the repository.
- **Test part**: 200 items, 100 context errors and 100 clean quotes, from four agents of 50 items each. Never read by the rule author before the measurement; only counts are printed.
- **Dev part**: 60 items from a fifth agent with the same brief. The rule author reads it and develops the cue lists on it. It is not part of the set and not counted toward the 300.
- **Item schema** (written by the agents): `{id, question, passages: [string], answer, quote_sentence, quote_passage, context_error, cause}` as in `definition.md`. The validator adds `answer_quote: [start, end]` and `quote: {passage, start, end}` by exact substring search: `quote_sentence` must occur once in the answer and equal one exact-splitter span, and its text without final punctuation must occur once in the quote passage.
- **Mechanical validation** before the pre-registration, without reading the content: schema, causes, quote length (at least 6 words), unique ids, the two substring searches, and that the matcher finds the quote. Failing items are dropped, and the drops are counted per reason and per label. Registered drop cap: if more than 10% of the test part is dropped, agents write replacements, validated the same way, before the pre-registration. If fewer than 300 items remain across the constructed test part and the natural half, more test items are written the same way.
- **Human spot check** (owner item): a human labels 40 test items drawn by a registered hash order, blind to the agent's label; agreement is reported beside T10 when done. Until then the constructed labels are model-written and labelled as such.
- **What the constructed half can claim.** It is taxonomy-matched: its errors follow the causes of §4.5 as one model phrases them, and the cues are developed on items from the same brief. Its result is a regression bound on that family of errors, not evidence about real answers. The natural half (and the human spot check once done) carries the claim about real data.

**Natural half** (label type: external human-labelled).

- Source: the M33 fit read (`runs/ragtruth-fit-m33.jsonl`, sha256 logged in the access log). Grouping key: `reference.groups` (the Phase 3 question groups).
- Candidates: answer sentences from the exact splitter (§4.4; `exact.sentences` in Python, the same splitter in Rust) that the frozen matcher matches in any passage. Because the Rust exact path uses the same splitter, every candidate is a report sentence; a span mismatch is a parity failure, not a drop.
- Sampling: one sentence per group, the candidate with the smallest `sha256("m33-natural:" + salt + ":" + id + ":" + index)`, where `salt` is the manifest salt. Every group with a candidate is in the set.
- Label: a context error when the sentence overlaps a RAGTruth hallucination span of any label type (evident or subtle conflict, evident or subtle baseless information) by at least one character for which `reference.has_content` holds. Labels are derived at measurement time and never looked at before it.
- Committed form: ids, sentence offsets and hashes only, no raw text (MS MARCO terms).

**Unit.** Every item is run as the full answer with its question and passages. The item maps to the report sentence whose span equals the item's sentence span. For constructed items `answer_quote` must equal one exact-splitter span; items where it does not are dropped by the mechanical validation and counted. For natural items the spans come from the splitter itself.

**Pre-registration** (`docs/prereg/2026-11-23-exact-context.md`), committed before any commit with cue lists or rule code:

- §4.5 verbatim, the item schema, the constructed test and dev hashes and counts, the natural sampling rule, its count and the hash of its id list, the hash order for the human spot check.
- The matcher code hash (`exact.py` at that commit).
- The analysis plan (§4.7) with its decision rule, and the rule freeze procedure: the rules are committed in one commit named in the results, before the measurement command runs. Any change after the measurement is exploratory and reported beside the registered number, never instead of it.

### 4.7 Measurement and decision rule

- **Released**: an item whose sentence `exact` returns as `supported`.
- **T10 per half**: context errors among released items, with the one-sided 95% Clopper-Pearson upper bound (`stats.clopper_pearson_upper`). The bound is the headline; the point estimate is the target.
- **Released** counts only items that both implementations release. An item where Rust and Python disagree is a parity failure, counted as not released, and listed beside T10.
- **Constructed primary**: the **miss rate**, errors released over errors in the test part, with its one-sided 95% CP upper bound. T10 on the constructed half is reported too, as required, and is described as dependent on the 50% error prevalence the set was built with.
- **Natural half**: conclusive only when at least k = 5 labelled errors are among the sampled candidates; otherwise it is reported as "uninformative: no errors to miss" with its numbers. The base rate of labelled errors among the candidates is part of its headline. The human spot check (owner item) is the confirmatory natural evidence.
- **Decision rule** for each T10 (n released, point estimate p, upper bound u): **confirmed** when u ≤ 1%; **within target, not confirmed** when n ≥ 50 and p ≤ 1% < u; **missed** when n ≥ 50 and p > 1%; **inconclusive** when n < 50 and u > 1%. Confirming needs about 299 released items with no error, which the constructed half (100 clean items) cannot reach by design; that is registered here, before the measurement. For the constructed half, a **utility floor** applies as well: released clean items over all clean items, with dropped clean items counted as held, must be at least 50%; below it the half is reported as "fails the utility floor" whatever its T10.
- **Wording.** "Within target" refers to the point estimate only. With n near 50–100, 0 errors still gives an upper bound of 3–6%. Every ledger row, results file and README line states the count, the point estimate and the bound together, as "k of n released quotes were context errors (p%; one-sided 95% upper bound u%)". No text may say "at most 1%" or "below 1%" unless the upper bound itself is ≤ 1%.
- **Pooled**: the two halves' counts added, reported as a pooled count with its bound and labelled "pooled across a balanced constructed set and a natural sample; not a population rate".
- **Secondary (registered)**: on the natural side, every fit answer sentence that `exact` releases (not one per group), Reported: the sentence-level labelled error rate (descriptive, no interval, because sentences of one group are not independent), and the group-level rate: groups with at least one released labelled error over groups with at least one released sentence, with its one-sided 95% Clopper-Pearson upper bound. Groups are the independent unit, and the CP bound stays informative at zero events.
- **Also reported**: release rate per label (errors held, clean items held), the reason counts, the dropped items per cause, and for the natural half the base rate of labelled errors among all sampled quotes.
- **Parity**: every item's request runs through the Rust CLI and the Python re-checker. Parity is the share of items where sentence spans, matches, offsets, verdict and reasons agree. Target 100%.
- **Pinning.** `exact-measure` records `git rev-parse HEAD` and refuses to run when any exact path is dirty (`crates/lumen-verify`, `crates/lumen-cli`, `crates/lumen-server`, `configs/exact-cues.json`, `python/lumen_lab/exact*.py`). The results name the rule-freeze commit.
- **Coverage on fit**: `lumen verify --assurance exact` over the M33 fit requests. Denominator: answers with at least one checkable sentence (the number excluded is reported). Reported: the share of checkable sentences released, the share of answers with every checkable sentence released, the share with at least one released, the same three over the RAGTruth primaries alone, and the raw counts. Label type: measured.
- **Output**: `benchmarks/results/exact-context.md` and `.json`, `benchmarks/results/exact-coverage.md` and `.json`.

### 4.8 Python re-checker

`python/lumen_lab/exact.py`, standard library only:

- `canonical`, `match_form`, `tokens`, `strip_citations`, `find_all`, `windows`, `decide(request, sentence_span) -> Decision`.
- `recheck(request, report) -> list[Difference]`: re-derives the exact splitter's spans and compares them with the report's sentences; then for each report sentence it re-derives the citations, the occurrences, the reasons and the verdict and compares them with the report.
- It does not recheck the language detection or the `checkable` classification; sentences skipped by them are compared by verdict and reason only.
- CLI: `lumen-lab exact-recheck --requests R --reports P` (exit 1 on any difference), `exact-natural` (the sampler), `exact-measure` (§4.7).

## 5. Files

New:

- `crates/lumen-verify/src/exact.rs` with unit tests; `crates/lumen-verify/tests/fixtures/exact-cases.json`, read by both test suites; `configs/exact-cues.json` (written at the rule freeze).
- `python/lumen_lab/exact.py`, `python/tests/test_exact.py`.
- `benchmarks/context/constructed-test.jsonl`, `constructed-dev.jsonl`, `natural.json` (ids and hashes), `definition.md`.
- `docs/prereg/2026-11-23-exact-context.md`.
- `benchmarks/results/exact-context.{md,json}`, `exact-coverage.{md,json}`.
- `docs/specs/phase-04-exact-assurance.md` and `-review.md`, `docs/devlog/M33.md`.

Changed:

- `crates/lumen-verify/src/{format.rs, check.rs, request.rs, lib.rs}`: `Options.assurance`, `VerifierInfo.assurance`, new reasons, the `answer_sentences` rule, `check_exact`.
- `crates/lumen-cli/src/verify.rs` and its argument definition: `--assurance`, no model load in exact, the exact view.
- `crates/lumen-server/src/api/verify.rs`: the exact path; the OpenAPI schema follows from `ToSchema`.
- `python/lumen_lab/cli.py`: the three commands.
- `docs/verify-format.md`, `docs/claims-ledger.md`, `CHANGELOG.md`, the book page on verification, README.

## 6. Data and control flow

```
spec (no cue lists) + exact.py matcher and windows (no cues) + tests       [commit]
definition.md → isolated agents (no tools) → constructed-test, constructed-dev
mechanical validation; natural sampler over the M33 fit read → natural.json
prereg with hashes, counts, plan, decision rule                             [commit]
cue lists and rules in Rust and Python, developed on constructed-dev only   [commit = rule freeze]
lumen verify --assurance exact (Rust) on the set → reports
lumen-lab exact-recheck → parity
lumen-lab exact-measure → exact-context results                             [commit]
lumen verify --assurance exact on fit requests → exact-coverage results     [commit]
ledger, docs, README                                                        [commit]
```

## 7. Edge cases

- **Fewer than 4 tokens after trimming.** `not_verbatim`.
- **Quote found only in an uncited passage when citations exist.** No occurrence: citations restrict the search, as in `standard`.
- **Same quote twice, or in two passages.** Every occurrence is judged; one held occurrence holds the sentence.
- **Repeated words** ("is is is is"). The overlapping search finds every start; Rust and Python share a fixture for it.
- **A match across a soft break.** Allowed; a match across a paragraph break never occurs, because the claim holds no double space.
- **Hard-wrapped attribution** ("Critics say\nthe limit is 5."). One sentence after the soft break, so `context_partial` fires.
- **A label line** ("Product B:\nThe price is $5."). One sentence, `context_partial`. With a blank line between them, the introducer rule fires.
- **An ellipsis in the answer and three dots in the passage.** They match.
- **Case.** The search folds ASCII case; any case difference in the occurrence fires `context_entity`. Non-ASCII case is not folded and does not match.
- **A not-English request.** Every sentence `unsupported_language`, as in `standard`.
- **`options.assurance: "exact"` with `options.mode` `default` or `lenient`.** Allowed; the mode is echoed and has no effect. `strict` stays `invalid-request`.
- **A citation tag on its own line** ("The limit is 5.\n[S1]"). The tag piece joins the sentence before it.
- **A numbered list** ("1.\nThe limit is 5."). The mark joins the sentence after it and is stripped from the claim.
- **"Dr. Smith said the limit is 5."** The abbreviation rule keeps it one sentence in passage and answer.
- **A passage cut mid-sentence** ("the limit is 5 for admins" cut to "…The limit is 5"). The quote sentence reaches the passage end without a sentence end, so `context_partial` fires. A cut start with a lowercase letter fires it too; a cut that happens to begin with a capital is not detectable and is a known miss.
- **"The limit is 5?" in the answer against "The limit is 5." in the passage.** Trim removes `?`, the answer edge holds it, `context_condition` fires.
- **A passage of thousands of repeats.** The search stops at the 17th occurrence; `context_repeated`.
- **`answer_sentences` with `exact`.** `invalid-request`.

## 8. Compatibility

- `standard` is the default; its verdicts, scores, reasons and report bytes are unchanged (the new field is skipped when `standard`), and the existing `Quoted` path in `claims.rs` is untouched.
- The format string stays `lumen-verify/0.1`. `options.assurance`, `verifier.assurance` and the new reasons are additions, listed under the format's changes. An exact report uses reasons a strict 0.1 reader may not know; such a reader sees an unknown reason on an `uncertain` sentence.
- The zero-request, `local_only` and `no_llm` tests are untouched.

## 9. Testing strategy

### 9.1 Tests that fail on the old code by assertion

Differential tests, one request under both presets:

- Passage "Critics say: The limit is 5." with answer "The limit is 5." and a citation to the passage: `standard` gives `supported` through the `Quoted` path; `exact` gives `uncertain` with `context_partial`.
- Passage "The limit is 5.5 today." with answer "The limit is 5." and a citation: the same pair for the right edge.

Tests of the new behaviour:

- `options.assurance: "exact"` is accepted and the report has `verifier.backend == "exact"` and `verifier.assurance == "exact"` (old: `invalid-request`).
- An exact report of a passage sentence quoted whole has verdict `supported` and evidence offsets equal to the passage substring, with curly quotes and an en dash in the passage and straight ones in the answer (old: rejected; the `standard` `Quoted` path folds no quotes).
- A unit test of `exact::find_all`: "The limit is 5" has no occurrence in "The limit is 5.5 today." (a direct test of the right edge, which old `locate` does not check).
- The CLI with `--assurance exact` and an empty models directory exits 0 with a JSON report whose sentence is `supported` (old: exit 3).
- The server with no verifier model answers an exact request 200 with a report (old: 503 `model-unavailable`).

Guards that must still pass (they pass on the old code too):

- A `standard` report has no `assurance` field and keeps its bytes (R10).
- The server still answers a `standard` request 503 without a model.
- `options.mode: "strict"` is still `invalid-request`.
- The zero-request, `local_only` and `no_llm` tests.

### 9.2 Other tests

- Normalisation: every fold, removal and whitespace class, `\r\n`, paragraph breaks; origin maps through the ellipsis expansion; Rust and Python agree on the shared fixture of cases.
- Matching: boundaries on both edges with their direction, overlapping occurrences, citations restrict, the token floor (`- - - -` has no tokens), trim of punctuation and quotes, non-ASCII text, offsets in code points with astral characters.
- Windows: soft and hard breaks, list marks, quote sentence across a split, introducer, heading finder.
- Each rule: one firing and one non-firing case per reason, and a two-occurrence case where only the second is held; the answer edge (`?` and `"`), both cut passage edges, the previous answer sentence, and the 17th occurrence.
- `exact` report: status, summary and `verified_text`; reasons sorted; `answer_sentences` rejected.
- Python re-checker: no difference on Rust output for the fixture set; a tampered offset, verdict, reason or a sentence span that leaves out a word is reported.
- Sampler: deterministic, one per group, reads only the given fit export.
- Measurement: Clopper-Pearson numbers on a hand example; the decision rule on each class and the floor case; zero released items gives "inconclusive", not a division error; the group-level secondary on a hand example.
- Splitter: Rust and Python give the same spans on the shared fixture, including tag-only pieces, list-mark pieces, every line-break character and the abbreviation list.

### 9.3 Checks

`cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all`; from `python/`: `uv run pytest`, `uv run ruff check .`, `uv run mypy lumen_lab`; the quality gate as `.github/workflows/eval-gate.yml` runs it, with a fresh `LUMEN_DATA_DIR`. The web app is not touched.

## 10. Risks

- **Constructed by a model.** Agents of the same model family as the rule author write the constructed half and its labels. Tool-free isolation keeps the rules unseen, but shared blind spots are possible. The natural half and the owner's human spot check are the checks against that.
- **Natural labels are not context labels.** RAGTruth marks hallucinations, not context errors. A verbatim sentence marked as hallucinated is almost always a context error, but one the annotators missed counts as clean. The published span-level agreement is 78.8%. The natural rate is therefore biased toward "met": it is a lower estimate of the true rate on that data, and every report of it says so.
- **Small natural n.** The natural half has one item per group, and the whole-sentence rule releases few of them. An inconclusive natural half is a likely, honest outcome; the registered secondary on all released fit sentences adds n.
- **Coverage.** Free-form LLM answers rarely quote, and the whole-sentence rule holds partial quotes. A low coverage is the expected result and is reported as is.
- **Retrieval mismatch without a heading.** "Product B was discontinued." from a passage that never names product A, for a question about A, has no window that names the other entity, so `context_entity` does not catch it. It falls under the §4.5 definition, so T10 measures it; no rule is added for it in this phase.
- **Non-ASCII symbols count as word characters.** Bullets, emoji and other symbols above U+007F can fire `context_partial` and count toward the token floor. Over-firing lowers coverage, not safety; a symbol claim must still match a passage verbatim on both boundaries.
- **Abbreviations** outside the shared list still split sentences early. That shortens the quote sentence, so a match can look whole when the real sentence is longer. This is a source of misses and is measured, not patched after the measurement.
- **Over-firing.** The heading and neighbour rules hold clean quotes. That lowers coverage, not safety; the utility floor makes a vacuous preset visible.

## 11. Alternatives considered

- **C1. NFKC normalisation.** Needs `unicode-normalization` in Rust and depends on the Unicode version on each side; parity would hinge on library versions.
- **C2. An NLI check of the context window.** It would bring back a model and lose the property that anyone can recheck.
- **C3. Extend `options.mode` with `exact`.** `mode` is reserved for strictness of the model path. Assurance is the roadmap's own axis (`standard|certified|high|exact`).
- **C4. Reuse `claims.rs::verbatim`.** It requires cited passages and a capital first letter and checks one edge. Changing it would change `standard` verdicts.
- **C5. Natural half from other corpora.** No other loaded corpus has human labels on answers.
- **C6. Cue rules on the lead and tail instead of the whole-sentence rule.** Cue lists cannot enumerate every truncation ("except", "other than", "in 2019 only"); the structural rule needs no list.
- **C7. Case-sensitive search.** Gives the same releases as folding plus `context_entity`, but loses the reason that tells the user why a near match was held.

## 12. Ambiguities resolved

- **A1.** "Normalised" means the fold set of §4.1, no Unicode normal form.
- **A2.** "Context error rate" is per released quote (the unit of a certificate), not per item in the set.
- **A3.** "Before the rules are written" means the prereg commit precedes every commit that adds cue lists or rule code. The matcher and the windows, which hold no cue, may precede it, because the sampler and validation need them.
- **A4.** "Connective text marked visibly as unverified" means every non-released sentence of the answer, shown in the human view with `[unverified]`, and present in the JSON report as `uncertain` with its reason.
- **A5.** "Coverage before the preset is advertised" means the README mentions `exact` only in the commit that also adds the coverage row to the ledger, or after it.
- **A6.** The format string stays 0.1, because every change is additive and `standard` reports keep their bytes.
- **A7.** "Combined" T10 is the pooled count of §4.7 with its label; the per-half results are the ones the decision rule reads.

## 13. Acceptance criteria

1. The pre-registration with set hashes, the analysis plan and the decision rule is committed before any commit with cue lists or rule code.
2. Python and Rust agree on 100% of the set (matches, offsets, verdict, reasons).
3. T10 is reported for constructed, natural and pooled, with point estimates and one-sided 95% CP upper bounds, and each half is classed by the registered rule (confirmed, within target but not confirmed, missed, inconclusive; natural: uninformative with fewer than 5 labelled errors), with the constructed miss rate and the parity failures beside it, whatever the result.
4. `exact` coverage on fit is in the ledger in or before the commit that mentions `exact` in the README.
5. `lumen verify --assurance exact` and `POST /v1/verify` with `options.assurance: "exact"` work without a model.
6. All tests in §9 pass; cargo test, clippy, fmt, pytest, ruff and mypy are clean; the quality gate passes.
7. Ledger rows carry label types; CHANGELOG, book, README, `verify-format.md` and the devlog are updated; owner items list their blockers.
