# Phase 2 specification: standalone verifier

Status: final (draft 4, after Goldfish pass 3). Roadmap: `docs/strategy/roadmap.md` revision 4, Phase 2. Interface: `docs/strategy/verifier-interface.md` draft 0.1. Evidence contract: `docs/strategy/evidence-contract.md` draft 0.1 (only its selector rules apply here).

## 1. Problem

Lumen checks answer sentences against evidence, but only inside its own pipeline.

1. **No standalone entry point.** The checker lives in `crates/lumen-server/src/verify.rs` (about 1,090 lines of code plus tests). It takes `lumen_core::pack::Source` and a chunk map from retrieval, and parses `[S1]` tags from the sentence. Another RAG application cannot hand it an answer and plain passages. There is no `lumen verify` command and no HTTP route for it.
2. **The clause fallback reports the wrong score** (audit point 2, `docs/strategy/audit.md:68`). In `assess` (verify.rs about 502–521), a sentence whose whole-sentence score is below the supported threshold is split into clauses. If every clause passes, the verdict becomes `Supported`, but `score` stays the whole-sentence best. On the owner's claim set the lowest "supported" score was 0.089, below the NLI partial threshold of 0.2. A reader of the score sees a weak number on a supported sentence, and any later threshold over scores (Phases 3–8) would mis-sort it.
3. **Three engine verdicts, no uncertainty.** `Verdict` is `Supported | Partial | Unsupported`, refined by `ClaimStatus` (`Quoted`, `Entailed`, `Partial`, `Unsupported`, `Contradicted`, `Stale`). A score just above the threshold is shown as supported with the same confidence as a score of 0.99. There are no machine-readable reasons.
4. **No baseline for batch throughput or whole-answer latency.** Ledger row 14 has per-claim latency (94 ms p50, 1.7 s p95 idle). Targets T8 (batch sentences per second) and T11 (added verification latency for a 5-sentence answer) are hopes with no measured baseline (roadmap §7).
5. **Distribution names are scattered** (G19). The name `lumen-verify` would appear in the crate manifest, the report and the format string, with no single place to rename it.

## 2. Requirements

- **R1. Crate.** A workspace crate `crates/lumen-verify` holds the claim checker moved from `verify.rs`, the request and report types, and the request checker. It depends only on `lumen-core`, `regex`, `serde`, `serde_json`, `sha2`, `hex`, `thiserror` and `utoipa` (all already `lumen-core` dependencies). It has no network crate in its normal or dev dependency tree (no `reqwest`, `hyper`, `tokio`, `ureq`, `h2`) and depends on `lumen-models` in neither. The caller hands it a loaded `Arc<dyn Verifier>`. `LexicalVerifier` (`lexical_overlap` on each premise, no model) moves from `lumen-models/src/lexical.rs` to `lumen_core::lexical` and `lumen-models` re-exports it, so the moved tests keep a real lexical verifier without a `lumen-models` dev-dependency.
- **R2. Engine uses the crate.** `lumen-server` re-exports the moved module as `lumen_server::verify`, so `answer.rs`, `mock.rs` and `lumen-cli/src/bench.rs` call the same code. `verify.rs` is deleted from the server.
- **R3. Weakest clause.** A sentence is *clause-decided* when the whole-sentence verdict is not `Supported`, it has more than one clause, and at least one clause held (scored at least `t_supported`). This includes a whole-sentence `Partial` that stays `Partial`. For a clause-decided sentence:
  - the score is the weakest clause: the minimum over all clauses of each clause's best entailment score. When every clause held, this is at least `t_supported`; when the verdict is partial it is the failing clause's score and may lie below `t_partial` (the score is a measurement, not clamped to the verdict band; the reason `weakest_clause` marks it);
  - evidence is the best premise of each clause that held, sorted by score descending (ties by premise order), deduplicated by span, truncated to 2, each with its clause score. Failing clauses contribute no evidence. `unmatched` is computed over the best premises of all clauses that held, before truncation. The `cited` fallback uses the first evidence span's tag;
  - consequence: R3 can change the verdict, status, evidence and `unmatched` of clause-decided sentences, not only the score. Today such a sentence usually ships with empty evidence, so `unmatched` holds every claimed number and name and `guard` downgrades `Supported` to `Partial`; with clause evidence the same sentence can stay `Supported`. `guard` reads `evidence.first()` for its swap and flip checks, so it now sees the best clause premise, and `Contradicted` can appear or disappear for these sentences.
  This holds in the engine and in the standalone checker. Sentences that are not clause-decided are unchanged.
- **R4. Plain passage input.** A request in format `lumen-verify/0.1` (§4.2) is checked against its passages only. Evidence spans are returned in passage coordinates, counted in Unicode code points.
- **R5. Five verdicts.** Each sentence gets `supported`, `partial`, `unsupported`, `contradicted` or `uncertain`. A sentence whose guarded engine status is `Entailed` and whose score lies in `[t_supported, t_supported + margin)` gets `uncertain` with reason `low_margin`, never `supported` (§4.4). Sentences that `guard` downgraded to `Partial` or `Contradicted` keep their verdict whatever their score.
- **R6. Margin from dev data.** The margin per backend is fitted on `benchmarks/labels/claims-human.jsonl` (owner, single labeller, raw labels, a dev set) by the rule in §4.6, stored as a constant and echoed in the report. It is labelled exploratory: the rule was written after the observation in `docs/strategy/audit.md:80`.
- **R7. Reason codes.** Each sentence carries zero or more of `no_entailing_passage`, `weakest_clause`, `number_mismatch`, `negation_mismatch`, `entity_mismatch`, `low_margin`, `unsupported_language`, `not_checkable`, assigned by §4.5.
- **R8. Language check.** A request tagged with a language other than English, or untagged text that the heuristic in §4.7 classifies as not English, gets `uncertain` with `unsupported_language` on every sentence.
- **R9. CLI.** `lumen verify` reads one request (JSON), many (JSONL), or `--answer` with repeated `--passage`; supports `--map`, `--out`, `--fail-on`, `--json` and limit flags; exits 0, 1, 2 or 3 (§4.8). It never downloads a model.
- **R10. HTTP.** `POST /v1/verify` on `lumen serve` takes one request and returns one report. It requires a bearer API key by default, even on localhost with no keys created, unless `LUMEN_VERIFY_OPEN=1`. It never downloads a model and never falls back to `lexical` silently: an absent or unloadable configured model is a 503. Errors are RFC 7807 problems with types `verify/invalid-request`, `verify/too-large` and `verify/model-unavailable`. It appears in the OpenAPI document.
- **R11. Limits.** 64 passages, 200 sentences and 1 MB per request by default; configurable by CLI flags and server environment variables; the server clamps the byte limit to its global 8 MB body limit. Over a limit is `verify/too-large`. At most two verify requests run at once on the server.
- **R12. Zero network.** Tests prove that the crate has no network dependency and no `lumen-models` dependency, and that `lumen verify` makes no request to a recording listener set as `HTTP_PROXY`, `HTTPS_PROXY` and `ALL_PROXY` in two cases: (a) `lexical`, exit 0; (b) `nli-deberta-v3-xsmall` configured with an empty models directory, exit 3, because the missing-model path must not try a download.
- **R13. Batched baselines.** The roadmap asks for a *batched* baseline (G8). `Verifier` gains `entailment_pairs(&self, pairs: &[(String, String)]) -> Result<Vec<f32>>` over (claim, premise) pairs, with a default that calls `entailment` per pair; `OnnxNli` overrides it with one `pair_logits` call over all pairs, which already groups pairs into token-bounded batches (`BATCH_TOKENS`). The standalone `Checker` batches across all sentences of a request (§4.11). Before any further optimisation, on the batched path and on `lite`, over the committed baseline input (§4.12): throughput (sentences per second) of `lumen verify` with the default verifier, p50/p95 per-request latency, and peak RAM for `lexical`, `nli-deberta-v3-xsmall` and `nli-deberta-v3-xsmall-fp32` (G9). T8 and the verification component of T11 are registered in the ledger from them, and the T8 kill rule is applied as the roadmap writes it (batched throughput below 12 sentences/s: T8 = measured + 25%). The ledger names what is batched (§4.11). Peak RAM is the process `PeakWorkingSet64` read by PowerShell while the process runs (`Start-Process -PassThru`, then a loop of `$p.Refresh()` and reading `PeakWorkingSet64` every 100 ms until `HasExited`, keeping the last value read), measured once per backend.
- **R14. Names.** `lumen_verify::DISTRIBUTION` (`"lumen-verify"`) and `lumen_verify::FORMAT` (`"lumen-verify/0.1"`) are the only definitions of these strings in code: the name is written once in a `macro_rules! distribution` used by both constants (`FORMAT = concat!(distribution!(), "/0.1")`). A test asserts `DISTRIBUTION == env!("CARGO_PKG_NAME")`.
- **R15. Tests.** Each behavioural change (R3, R5, R7, R8, R10 auth) has a test that fails on the old code, or on a committed red skeleton, by an assertion, not by a compile error (§9.1).
- **R17. Shape sniffing.** `lumen verify` reads Ragas rows (`response`, `retrieved_contexts`, optional `user_input`) and DeepEval rows (`actual_output`, `retrieval_context`, optional `input`) without `--map` (G6, principle 5): a row with no `format` field and exactly one of these shapes is mapped to a request. A row matching neither, or both, is an input error unless `--map` is given. The HTTP route takes only the native format.
- **R16. No regressions.** Existing verifier unit tests move with the code and pass unchanged, except where R3 changes an asserted score, verdict, evidence or `unmatched` (each such change listed in the devlog with old and new value). The devlog also lists any change R3 makes to quality-gate metrics or to `answer.rs` behaviour. `cargo test --workspace`, clippy, fmt and the CI-style quality gate pass.

## 3. Current architecture

- `crates/lumen-server/src/verify.rs`
  - Public: `citations`, `answer_sentences` (byte offsets), `strip_citations`, `Thresholds` / `thresholds(id)` (lexical 0.6 / 0.35; NLI 0.5 / 0.2), `Evidence { question, sources, chunks }`, `check`, `guard`, `mark_stale`, `contradiction`, `assess`, `unmatched`, `clauses`, `extractive_answer`, `verified_text`, `judged`, `coverage`, `dropped`.
  - `premises` turns cited sources' chunks into prose sentences of at least 12 characters, with char offsets `chunk.start + CharMap::to_char(s)`, and collapsed whitespace in `text`.
  - `assess`: exact quote or code line → `Quoted`, score 1.0. Otherwise the three lexically closest premises are scored by `Verifier::entailment`, then two joined windows, then `in_context` with the question; the best score sets the verdict; the clause fallback runs when the verdict is not supported; `unmatched` collects numbers and names absent from support.
  - `guard`: a one-word swap or a negation flip against the top evidence → `Contradicted`; unmatched tokens downgrade `Supported` to `Partial`.
  - `contradiction` (staged only): a premise with overlap ≥ 0.6 and a conflicting number, or overlap ≥ 0.8 and a negation mismatch → `Contradicted`.
- Callers: `answer.rs:24` (`check`, `answer_sentences`, `citations`, `coverage`, `dropped`, `extractive_answer`, `judged`, `mark_stale`, `strip_citations`, `verified_text`, `Evidence`), `mock.rs:15` (`extractive_answer`), `lumen-cli/src/bench.rs` (`assess`, `guard`, `Evidence`, `answer_sentences`).
- Score consumers: `ClaimCheck.score` is displayed in `mcp.rs` (about 378) and `provenance.rs` (about 61), stored in traces and read by the lab's bakeoff. No engine decision reads it.
- Models: `lumen_models::load_verifier(id, root)` returns `LexicalVerifier` for `lexical`, else downloads if absent then loads ONNX. `download::present(spec, root)` checks the files; weights are `<root>/<id>/model.onnx`. `Engine::verifier(id)` caches loaded verifiers and falls back to `lexical` on a load error.
- HTTP: `api/guard.rs` protects `/v1/*`; a key is required only when `LUMEN_REQUIRE_AUTH` is set or a key exists, and otherwise only loopback hosts are served. `api/error.rs` builds problem types as `/problems/<status-slug>`.
- `lumen serve` binds `127.0.0.1` by default.

## 4. Proposed design

### 4.1 Crate layout

```
crates/lumen-verify/
  Cargo.toml
  src/lib.rs        DISTRIBUTION, FORMAT, re-exports
  src/claims.rs     verify.rs moved, plus assess_cited, contradiction_cited and the weakest clause
  src/format.rs     Request, Passage, Citation, Options, Report, SentenceReport, EvidenceReport, VerdictName, Reason, Status, Summary, VerifierInfo
  src/request.rs    Limits, parse and validate, Problem kinds, VerifyError
  src/check.rs      Checker { verifier, backend_sha256, margin } and check(&Request) -> Result<Report, VerifyError>
  src/language.rs   the English check
  src/margin.rs     per-backend margins
  src/batch.rs      Recorder and Prefetched: the cross-sentence batch (§4.11)
```

`lumen-server` adds `pub use lumen_verify::claims as verify;` in `lib.rs` and removes `mod verify`. Inside the server, `crate::verify::…` keeps working through the re-export.

Explicit citations. Today `assess` and `contradiction` read `[S\d+]` tags from the sentence to choose `cited`, and `verbatim` returns `None` when `cited` is empty. The bodies move into `assess_cited(verifier, index, sentence, offsets, evidence, cited: &[String])` and `contradiction_cited(…, cited: &[String])`; `assess` and `contradiction` become wrappers that pass `citations(sentence)`, so the engine is unchanged. The standalone checker strips `[S\d+]` tags from the sentence and passes the request's cited passage ids, or every passage id when the sentence has no citation entry, so an uncited verbatim quote still becomes `Quoted`.

### 4.2 Request

As interface §2, with these decisions:

- `format` must be `lumen-verify/0.1` (exact). A different minor `0.x` or major is `invalid-request`.
- Top-level fields: `format` (required), `id` (optional string, echoed in the report), `question` (optional), `answer` (required, non-empty after trimming), `passages` (required), `answer_sentences`, `citations`, `options` (optional).
- `question`: when present it is used exactly as in the engine, by `in_context` and `unmatched` (a question word in the claim does not count as unmatched). It is not echoed. This differs from interface §2, which said it has no effect in 0.1; the engine's behaviour wins so that the standalone and engine verdicts agree. Recorded in `docs/verify-format.md`. Standalone and engine use the same rules; their scores can still differ slightly with an NLI backend because standalone scores pairs in cross-sentence batches (§4.11).
- `passages` is an array of objects `{id, text, source?, revision?, offset?}` or of plain strings; string `i` gets id `p{i+1}`. Ids must be unique and non-empty. At least one passage is required. `source` and `revision` (strings) are echoed on each evidence span; `offset` (code points of the passage inside its source document) is added to the evidence offsets and returned as `source_start`/`source_end`.
- `citations: [{sentence, passages}]`: indices must exist; passage ids must exist. A cited sentence is checked against its cited passages only; others against all passages (§4.1). `[S1]`-style tags inside `answer` are stripped from the checked text as in the engine but never used to select passages.
- `answer_sentences`: `[start, end]` code-point pairs, sorted, non-overlapping, `start < end ≤ len`, each containing a letter or digit. Absent: Lumen splits with `answer_sentences` and converts byte offsets to code points.
- `options.mode`: `default` only. `strict` is removed from 0.1 and returns `invalid-request` naming Phase 4 (`exact`); see §8.
- `options.language`: BCP 47. `en` or `en-*` is English. Any other tag → R8.
- Unknown top-level fields are rejected (`deny_unknown_fields`) so a typo does not silently drop citations.
- Passage and answer text are used exactly as given, with no normalisation (no CRLF folding, no removal of invisible characters), so every returned offset slices the caller's own string and every `quote` is an exact substring of what was sent. `premises` still collapses whitespace in its internal premise text for scoring; offsets come from its char map, not from the collapsed text.

Each passage becomes a synthetic `Source` and one `Chunk`, as `lumen-cli/src/bench.rs::evidence` already does: `Chunk { id: passage id, index_id: "verify", document_id: passage id, revision: 1, ordinal: i, start: 0, end: char count, heading_path: [], text, tokens: token_count(text) }` and `Source { tag: passage id, document_id: passage id, revision: 1, chunk_ids: [passage id], start: 0, end: char count, text, tokens, score: 1.0 }`. So `premises` computes code-point offsets inside the passage. The engine's numeric `revision` is internal; the request's string `revision` is only echoed.

### 4.3 Report

As interface §3, with:

- `verifier`: `{name: DISTRIBUTION, version: CARGO_PKG_VERSION, backend: verifier.id(), backend_sha256, calibration: null, mode: "default", uncertain_margin}`. `backend_sha256` is the hex SHA-256 of `<models_dir>/<id>/model.onnx`, computed once per loaded backend, `null` for `lexical`. The server computes it inside `spawn_blocking` on first load and keeps it in a `HashMap<String, String>` beside the verifier cache in `Engine`; the CLI computes it after `present` returns the model directory and before checking. The actual backend id is reported, so a server that fell back to `lexical` says so.
- Top level: `format`, `id` (echoed when given), `verifier`, `status`, `sentences`, `summary`, `verified_text`.
- `sentences[]`: `index`, `start`, `end` (code points in `answer`), `text` (the exact substring), `verdict`, `score` (raw, rounded to 4 decimals), `probability: null`, `reasons`, `evidence[]` with `passage`, `start`, `end` (code points in the passage), `quote` (the exact passage substring at those offsets, not the whitespace-collapsed premise), `score`, and `source`, `revision`, `source_start`, `source_end` when the passage gave them.
- `status` (resolves interface Q4), first rule that matches:
  1. `contradicted` if any sentence is contradicted;
  2. `uncertain` if no sentence is checkable (all `not_checkable` or `unsupported_language`) or every checkable sentence is `uncertain`;
  3. `supported` if every checkable sentence is supported;
  4. `unsupported` if no checkable sentence is supported or partial;
  5. `partial` otherwise.

  A checkable sentence is one without `not_checkable` or `unsupported_language`. Examples: one unsupported plus one uncertain → `unsupported`; one supported plus one uncertain → `partial`; one partial → `partial`.
- `verified_text`: a new function over report verdicts (not the engine's `verified_text`, which works on engine statuses): the exact `answer` substrings of sentences whose report verdict is `supported`, joined by a single space, or `""`. `low_margin` sentences are excluded. Always present in 0.1 output.
- `summary`: counts per verdict over all sentences.

### 4.4 Verdict mapping

From the guarded `ClaimCheck` of each sentence:

| Engine | Report verdict |
| --- | --- |
| `Quoted` | `supported` |
| `Entailed`, score ≥ `t_supported + margin` | `supported` |
| `Entailed`, score < `t_supported + margin` | `uncertain` + `low_margin` |
| `Partial` | `partial` |
| `Unsupported` | `unsupported` |
| `Contradicted` | `contradicted` |
| `Stale`, or no status | `unsupported` (unreachable in standalone: no source is stale and `guard` always sets a status; listed so the `match` is exhaustive) |

`Entailed` from the clause fallback has score = weakest clause ≥ `t_supported` (R3), so the margin applies to it too. Quoted is read from `ClaimStatus::Quoted`, never from the score. The standalone checker runs `contradiction_cited` first (as the engine does for staged answers), then `assess_cited` and `guard`.

The engine's own decisions do not use the margin in Phase 2: answers, abstention and stored traces keep the three-verdict policy. Adopting `uncertain` in the engine changes what users see and is decided with the assurance levels (Phases 4–8). See §12 A1.

### 4.5 Reasons

| Reason | Rule |
| --- | --- |
| `not_checkable` | after stripping citations the sentence has no content word (`lumen_core::text::content_words` empty) and no number token, or its lowercased words, without punctuation, form one of the committed `SOCIAL` phrases (`thanks`, `thank you`, `you're welcome`, `sure`, `hope this helps`, `glad to help`, `happy to help`, `good luck`); verdict `uncertain`, no backend call. "Thanks!" is not checkable; "It is 42." is checkable |
| `unsupported_language` | R8; verdict `uncertain`, no backend call |
| `low_margin` | §4.4 |
| `weakest_clause` | the sentence is clause-decided (R3) |
| `no_entailing_passage` | verdict `unsupported` and no evidence span at or above the partial threshold |
| `number_mismatch` | verdict `partial` with some `unmatched` token that is a number token; or verdict `contradicted` with `Contradiction::Number` recorded |
| `entity_mismatch` | verdict `partial` with some `unmatched` token that is not a number token; or verdict `contradicted` with `Contradiction::Entity` recorded, or with nothing recorded, so every contradicted sentence has at least one reason |
| `negation_mismatch` | verdict `contradicted` with `Contradiction::Negation` recorded |

A *number token* (`is_number_token`) contains a digit and consists only of digits and `.`, `,`, `_`, or is, lowercased, a member of `NUMBER_WORDS`. It is used instead of `numbers()`, which returns nothing for a bare token, because `unmatched()` returns normalised tokens (`"3"`, `"1000"`, `"4"` for "four"). `swapped()` needs content words longer than two characters, so a one-digit swap (4 to 5) is caught only by the conflicting-number rule of `contradiction_cited`, which the standalone checker runs first; `limits.md` says so.

`ClaimCheck` gains `clause_decided: bool` (serde-skipped when false, so stored traces and API output are unchanged for other sentences), so `weakest_clause` needs no recomputation. It also gains `contradictions: Vec<Contradiction>` (`Number`, `Negation`, `Entity`; `#[serde(skip)]`, so no output changes), filled where the contradiction is found: `contradiction_cited` pushes `Number` for its conflicting-number rule and `Negation` for its negation rule; `guard` pushes `Number` for a swapped word that is a number token, `Entity` for any other swapped word, and `Negation` for `flipped`. Contradicted reasons are read from it, so an unrelated unmatched number never turns a name swap into `number_mismatch`. Reasons are sorted in the order of the table and deduplicated.

### 4.6 Margin (exploratory)

Data: `benchmarks/labels/claims-human.jsonl`, 100 rows (35 supported, 4 partial, 61 unsupported), owner raw labels, single labeller. It is a development set: it is not a Phase 3 split and no frozen held-out data is read. The rule below was written after `docs/strategy/audit.md:80` reported that NLI "supported" verdicts below 0.8 were 3 of 3 wrong; the fit is therefore not blind and is labelled exploratory.

Procedure:

1. Run `lumen lab verify-bench` (after R3) on the 100 rows for `lexical` and `nli-deberta-v3-xsmall`. Its rows gain a `status` field (`quoted`, `entailed`, …) so Quoted is read directly, and a `contradicted` boolean from running `contradiction` before `assess`, as the standalone checker does. Existing fields keep their values. The bench gives each claim its premise as cited source `S1`; the standalone path passes every passage id as cited (§4.1), which for one passage selects the same premises.
2. Drop every row with `contradicted: true` (the standalone checker reports those as `contradicted`, so they never reach the margin). All 100 claims are English; the 10 rows with `construction: foreign` are claims taken from a different passage than their premise (9 labelled unsupported), exactly the errors the margin should catch, so they are kept.
3. For each backend and each `m ∈ {0, 0.05, …, 0.45}`, count among guarded `Supported` rows with `status != quoted` and score in `[t_supported, t_supported + m)`: `bad` = human label `unsupported` or `partial`, `good` = human label `supported`.
4. Choose the `m` that maximises `bad − good`; ties go to the smaller `m`. If the best `bad − good` is below 3, `m = 0` (one or two rows do not move a default).
5. Record per backend: `m`, `bad`, `good`, the rows in the band, and whether `m` sits at the grid edge (0.45), labelled human-labelled (single labeller, raw), exploratory, in `benchmarks/results/verifier-margin.md` and a ledger row. Only the two measured backends get a fitted margin; other NLI backends use the xsmall value, and the report states the backend.

The lab command `lumen-lab margin --scores <verify-bench.jsonl> --claims <labels>` implements steps 2–4 and prints the table. Its unit tests use constructed rows.

### 4.7 Language check

- `options.language` present: English iff the primary subtag is `en` (case-insensitive).
- Absent: the answer is not English if either holds:
  - at least 20 letters, and more than 30% of letters are outside Latin scripts (`char::is_alphabetic` and not in `U+0000–U+024F`, `U+1E00–U+1EFF`);
  - at least 12 words, and fewer than 5% of words are in `ENGLISH_FUNCTION_WORDS`, a list of 50 words committed in `language.rs`: the, of, and, to, a, in, is, it, that, for, on, was, with, as, be, by, at, this, are, or, from, not, but, have, an, they, which, you, were, has, had, their, we, can, if, all, will, there, been, one, would, more, when, its, so, no, do, than, other, into. A unit test pins its length and checks known sentences;
  - at least 12 words, and more words are in `OTHER_FUNCTION_WORDS` than in `ENGLISH_FUNCTION_WORDS`. `OTHER_FUNCTION_WORDS` is a committed list of German, Spanish, French, Italian and Portuguese function words that are not English words: der, das, und, ist, nicht, ein, eine, mit, auf, für, den, dem, des, sich, auch, el, la, los, las, del, que, por, para, con, una, es, se, les, le, du, et, est, une, pas, pour, dans, qui, sur, il, di, che, per, della, non, sono, um, os, não, uma. Words shared with English (die, a, in, an, no, so, was, will) are left out of it.
- Precedence: a sentence that would get both `not_checkable` and `unsupported_language` gets only `unsupported_language`.
- Short answers below both sizes are treated as English. The check never calls a model. Tests cover untagged German, Spanish, French and Japanese (not English) and untagged English prose and code-heavy English (English). False positives and negatives are listed as risks (§10).

### 4.8 CLI

```
lumen verify [INPUT] [--answer TEXT --passage TEXT ...] [--question TEXT]
             [--map K=V,...] [--out PATH] [--json] [--fail-on EXPR]
             [--max-passages N] [--max-sentences N] [--max-bytes N]
```

- `INPUT` is a path or `-` (stdin). The content is one JSON value (a request) or JSONL (one request per non-empty line); a document whose first non-whitespace character is `{` and which parses as a single value is JSON, otherwise it is read as JSONL.
- `--answer`/`--passage` builds one request (passages `p1…`). `INPUT` and `--answer` are mutually exclusive.
- `--map answer=response,passages=contexts,question=query,id=qid`: each input row is read as an arbitrary object and the listed request fields are taken from the named keys; `format` is set to `FORMAT`. Unmapped request fields keep their own names when present. Keys must be request fields; an unknown key is an input error.
- Output: JSONL reports (one line per request, in input order) to `--out` or stdout. With `--answer` and without `--json`, a short human table is printed instead: one line per sentence with verdict, score and reasons, then the status.
- A one-line summary goes to stderr: requests, sentences, seconds spent checking (after load), sentences per second, per-request p50/p95 ms, and `pairs_batched` / `pairs_live` (§4.11). The baselines (R13) read it; peak RAM is read outside the process (R13).
- `--fail-on`: comma-separated `METRIC OP NUMBER`, `METRIC` a verdict name (sentence count over all reports) or `<verdict>_rate` (count over checkable sentences, 0 when none), `OP` `>` or `>=`. Exit 1 if any expression is true.
- Exit codes:
  - 0: done, no `--fail-on` expression true.
  - 1: a `--fail-on` expression is true. Reports are still written.
  - 2: input error. Every line is parsed and validated before any check runs; the first error is printed to stderr as a problem JSON (`type`, `title`, `status`, `detail` naming the line) and nothing is written to the output.
  - 3: the configured verifier model is not present (`download::present`), or loading it fails (including a build without the `onnx` feature). The message names `lumen pull <id>`. Nothing is downloaded: `load_verifier` is called only after `present` returned the model directory, and `load_verifier` does not download a present model.
- The verifier id is the active pipeline's `verify.model` (`LUMEN_PIPELINE`), as for `serve`.

### 4.9 HTTP

- `POST /v1/verify`, body a request, response 200 with a report, `application/json`.
- Auth: the general guard runs first. Then the handler requires a known bearer key (`Caller::Key`) unless `ServerConfig.verify_open` is true (read from `LUMEN_VERIFY_OPEN` = `1` or `true` at startup; tests set the field, never the process environment). Without one: 401 with the standard unauthorized problem and detail `"/v1/verify needs an API key: run lumen key create (any active key makes every /v1 route and /mcp require a key), or set LUMEN_VERIFY_OPEN=1 on a trusted single-user machine"`. `api.md` states the same side effect.
- The verifier comes from a new `Engine::strict_verifier(id)`: it returns a cached verifier if one is loaded and its `id()` equals the requested id (a cached lexical fallback stored by `Engine::verifier` is not used); otherwise it checks `download::present(spec, models_dir)` (`lexical` is always present), loads with `load_verifier`, caches and returns it. Absent, unknown id, or a load error (including no `onnx` feature) → 503 `verify/model-unavailable` naming `lumen pull <id>`. It never calls the falling-back `Engine::verifier` and never downloads. The backend reported is the one actually loaded.
- A body over `max_bytes` → 413 `verify/too-large`, checked on the collected body bytes before parsing; `max_bytes` is clamped to the router's 8 MB `DefaultBodyLimit`. A larger body is rejected by axum's limit while the extractor collects it, so the handler takes `Result<Bytes, BytesRejection>` and maps a length-limit rejection to the same `verify/too-large` problem; a test sends a 9 MB body and expects that type. Parse or validation error → 400 `verify/invalid-request`. Over passages or sentences → 413 `verify/too-large`.
- Problem types are `/problems/verify/invalid-request`, `/problems/verify/too-large`, `/problems/verify/model-unavailable`, `/problems/verify/busy`. `ApiError` gains an optional `kind: Option<&'static str>` that overrides the slug.
- Checking runs in `spawn_blocking`. It goes through `admit` like `/v1/ask`, then tries to take one of two permits of a verify semaphore with `try_acquire_owned`; when none is free the request is rejected at once with 503 `verify/busy` and `Retry-After: 1`, so a burst cannot occupy every blocking thread or queue behind long NLI jobs. A test holds both permits and expects that problem. The 200-sentence cap bounds one request's work (about 200 × 3 `entailment` calls); a wall-clock timeout is not added because a blocking ONNX call cannot be cancelled. Accepted in §10.
- Limits from `LUMEN_VERIFY_MAX_PASSAGES`, `LUMEN_VERIFY_MAX_SENTENCES`, `LUMEN_VERIFY_MAX_BYTES` in `ServerConfig`.
- OpenAPI: request and report schemas via `utoipa::ToSchema` on the format types (utoipa is already a `lumen-core` dependency; `lumen-verify` adds it with the same version).

### 4.10 Names

`lib.rs`: `macro_rules! distribution { () => { "lumen-verify" }; }`, `pub const DISTRIBUTION: &str = distribution!();` and `pub const FORMAT: &str = concat!(distribution!(), "/0.1");` (R14). A test asserts `DISTRIBUTION == env!("CARGO_PKG_NAME")`. The name check against crates.io and PyPI is an owner task (G19, §10 of the roadmap).

### 4.11 Cross-sentence batching

`batch.rs` defines two `Verifier` wrappers. Both keep `id()` equal to the inner id, because `thresholds()` depends on it, and use `Mutex` and `AtomicUsize` for their state, because `Verifier: Send + Sync`.

- `Recorder` returns 0.0 for every pair and stores the pairs asked for.
- `Prefetched` holds an inner verifier and a cache of (claim, premise) scores. `entailment(claim, premises)` answers cached pairs from the cache and sends only the missing ones to `inner.entailment`, counting them as live.

`Checker::check` works in two rounds:

1. **Record.** Run every checkable sentence through `contradiction_cited`, `assess_cited` and `guard` with the `Recorder`. With every score at 0.0 every score-dependent branch of `assess` is taken: the closest premises, the windows when the premises are spread, the `in_context` pair when a question is given, and every clause's premises. The recorded set is therefore a superset of what the real check asks for.
2. **Replay.** Score all recorded pairs in one `inner.entailment_pairs` call, fill the cache, then run the real check through `Prefetched`. Every pair is expected to be a cache hit; `pairs_live` counts misses, and a test asserts it is 0 for a stub and for `lexical`. Pairs scored but never read are counted as `pairs_unused`.

The pair order is fixed: `entailment_pairs` takes (claim, premise), as `entailment` does, and `OnnxNli` flips each pair to (premise, claim) internally, as its `entailment` does. A test with an asymmetric stub that overrides `entailment_pairs` checks the order the checker sends.

Equality. With a deterministic per-pair backend (stubs, `lexical`) the batched report equals the unbatched one; a test asserts it. With an NLI backend a pair's score can depend on its batch: the default backend is dynamically quantized INT8, whose activation scale is computed over the whole batch tensor, and padding differs per token-bounded group. So standalone and engine scores can differ slightly. The difference is measured, not assumed: an `#[ignore]` test needing the model compares `entailment_pairs` with per-pair `entailment` on fixed pairs (tolerance 0.02), and the baseline run records the share of sentences whose verdict differs between batched and unbatched checking of the 100 dev claims (§4.12), as a measured ledger row. If that share exceeds 2%, batching is limited to pairs of the same sentence and the change is recorded.

The stderr summary reports `pairs_batched`, `pairs_live` and `pairs_unused`; the ledger's T8 text says that every pair of a request is scored in one batched call. The engine path is unchanged in Phase 2.

### 4.12 Baseline input

`lumen-lab verify-input --claims benchmarks/labels/claims-human.jsonl --out benchmarks/verify-baseline/` writes two committed files, built from the 100 dev claims and their premise text, with no question field:

- `single.jsonl`: 100 requests, one per claim, the claim as the answer and its premise as the only passage. Used for p50/p95 latency (100 requests behind p95) and for the batched-versus-unbatched verdict comparison.
- `five.jsonl`: 20 requests, claims grouped five at a time in file order, the five premises as passages. Used for throughput (100 sentences).

The report states the per-status mix of each run (quoted, entailed, partial, unsupported, contradicted, uncertain, not checkable), so a run full of verbatim quotes cannot pass as a throughput figure. Each file is run once, idle, with the machine state recorded.

## 5. Files

| File | Change |
| --- | --- |
| `Cargo.toml` | `lumen-verify` in `workspace.dependencies` |
| `crates/lumen-verify/**` | new crate (§4.1); `claims.rs` is `git mv` of `verify.rs` |
| `crates/lumen-server/Cargo.toml`, `src/lib.rs` | depend on and re-export `lumen-verify` |
| `crates/lumen-server/src/api/verify.rs` | new route handler |
| `crates/lumen-server/src/api/mod.rs` | route, OpenAPI paths and schemas |
| `crates/lumen-server/src/api/error.rs` | `kind` override |
| `crates/lumen-server/src/engine.rs` | `strict_verifier`, backend hash map |
| `crates/lumen-core/src/events.rs` | `ClaimCheck.clause_decided: bool` with `#[serde(default, skip_serializing_if = "std::ops::Not::not")]`, so old traces deserialise and output is unchanged when false |
| `crates/lumen-server/src/plan.rs`, `provenance.rs`, tests | `clause_decided: false` in `ClaimCheck` literals |
| `crates/lumen-core/src/traits.rs`, `src/lexical.rs` | `Verifier::entailment_pairs`; `LexicalVerifier` moved here |
| `crates/lumen-models/src/lexical.rs`, `src/onnx.rs` | re-export `LexicalVerifier`; `OnnxNli::entailment_pairs` |
| `crates/lumen-cli/src/bench.rs` | `status` and `contradicted` fields on scored rows |
| `crates/lumen-server/src/config.rs` | verify limits, `verify_open` |
| `crates/lumen-cli/src/main.rs`, `src/verify.rs` | `Verify` command |
| `crates/lumen-cli/tests/verify.rs` | CLI behaviour and zero-request tests |
| `crates/lumen-server/tests/api.rs` | `/v1/verify` tests |
| `python/lumen_lab/margin.py`, `verify_input.py`, `cli.py`, `tests/test_margin.py`, `tests/test_verify_input.py` | margin rule; baseline input generator |
| `benchmarks/verify-baseline/single.jsonl`, `five.jsonl` | committed baseline input (§4.12) |
| `benchmarks/results/verifier-margin.md`, `verify-baseline.md` | measured results |
| `docs/book/src/cli.md`, `api.md`, `concepts.md`, `limits.md`; `README.md`; `CHANGELOG.md`; `docs/claims-ledger.md`; `docs/devlog/M31.md`; `docs/strategy/verifier-interface.md` is the owner's and is not edited; the finalised format is `docs/verify-format.md` | docs |

## 6. Data and control flow

```
request JSON ─ parse/validate (limits, ids, offsets) ─ language check
   └─ per sentence: not_checkable? ─ contradiction(pre-check) ─ assess_cited ─ guard
        └─ map to verdict + margin + reasons ─ evidence offsets → quotes
   └─ status, summary, verified_text ─ report JSON
```

The engine path is unchanged except for R3 (score, evidence and the verdict effects in R3's consequence).

## 7. Edge cases

- Empty `answer` or whitespace only → `invalid-request`.
- A passage with no prose sentence of 12 or more characters yields no premise; sentences checked only against it are `unsupported` with `no_entailing_passage`. Documented in `limits.md`.
- Passages that are code: premises use `prose_text`, so fenced code is skipped except via `quoted_code`/`code_line` exact matching, as in the engine.
- Duplicate passage ids, a citation to a missing id or sentence, overlapping `answer_sentences` → `invalid-request` with a detail naming the field.
- `answer` with astral-plane characters (emoji): offsets are code points, quotes are cut by code points; a test uses one.
- A JSONL line that is valid JSON but not an object → input error naming the line.
- `--fail-on` with an unknown metric or operator → exit 2.
- Lexical backend: thresholds 0.6/0.35 apply; margin from §4.6 for `lexical`.

## 8. Compatibility

- Engine behaviour: R3 can change the score, verdict, status, evidence and `unmatched` of clause-decided sentences (R3, consequence), and so the answer text `answer.rs` builds from verdicts. Every other sentence is unchanged; the margin is not applied in the engine. Stored traces keep their old values; nothing recomputes them. The devlog lists observed changes in tests and gate metrics.
- `lumen_server::verify` paths stay valid through the re-export.
- Format changes against the interface draft: `strict` mode removed from 0.1; `verifier.uncertain_margin` and `verified_text` added; status rule 4 reworded (§4.3); unknown fields rejected; `uncertain` added as a status. `docs/verify-format.md` records 0.1 as final; the owner's draft stays as history.
- `--provenance` (interface §7), the Python package, the GitHub Action and baseline-relative thresholds are not in Phase 2 (roadmap Phases 10b and 11).

## 9. Testing strategy

### 9.1 Tests that fail on the old code by assertion

Order of work: (i) `git mv` the module into the crate with no behaviour change and commit; (ii) commit a red skeleton: `ClaimCheck.clause_decided` (always false), `Verifier::entailment_pairs` with its default, the format types, `Reason`, and a `Checker::check` that maps every sentence to `unsupported` with no reasons and `uncertain_margin: 0`, plus the route returning that report with no extra auth and its verifier from the falling-back `Engine::verifier`; (iii) add the tests below and record in the devlog the failing assertion of each against (i) or (ii); (iv) implement. A test that fails only by a compile error does not count.

1. **Weakest clause, supported** (`claims.rs`, against (ii)): a stub `Verifier` scores the whole sentence 0.1 and the two clauses 0.9 and 0.6. Old: verdict supported, score 0.1, evidence empty. Asserts, in this order, `score == 0.6`, evidence non-empty, then `clause_decided`.
2. **Weakest clause, partial** (against (ii)): whole sentence 0.3, clauses 0.9 and 0.1. Old: partial, score 0.3. Asserts verdict partial and `score == 0.1`.
3. **Margin** (against (ii)): a stub scores 0.52; margin 0.1. Asserts verdict `uncertain` with `low_margin`.
4. **Reasons** (against (ii)): digit swap (passage "The timeout is 30 seconds.", answer "The timeout is 60 seconds.") → `contradicted` + `number_mismatch`; word swap ("four" to "five") → `number_mismatch`; a name swap in a sentence that also has an unmatched number → `entity_mismatch` and not `number_mismatch`; negation → `negation_mismatch`; no matching passage → `no_entailing_passage`; "Thanks!" → `not_checkable`; "It is 42." is checked.
5. **Explicit citations** (against (ii)): the answer contains "[S1]" and quotes a passage whose id is `doc-a`, with no citation entry. Asserts `supported`, evidence passage `doc-a`, and quote equal to the quoted text.
6. **Language** (against (ii)): a German answer with `language: "de"` → all `uncertain`; untagged Japanese, German, Spanish and French text → all `uncertain`; untagged English → not.
7. **HTTP auth** (against (ii)): on localhost with no key, `POST /v1/verify` → 401; with a created key → 200; with `ServerConfig.verify_open = true` → 200.
9. **Clause evidence keeps a numbered claim supported** (against (ii)): "The pool has 4 workers, and each worker owns a queue." with the whole sentence scored 0.1 and both clauses 0.9; the premises contain "4". Old: empty evidence, `unmatched` holds "4", `guard` gives partial. Asserts verdict supported and `unmatched` empty.
8. **HTTP no fallback** (against (ii)): pipeline `verify.model: nli-deberta-v3-xsmall`, empty models dir → 503 `verify/model-unavailable` (the skeleton uses `Engine::verifier` and returns 200 with `lexical`).

### 9.2 Other tests

- Request validation table test (every §7 case → the right problem type).
- Offsets: report `start/end` slice `answer` by code points to `text`; evidence `start/end` slice the passage to `quote`. One case uses CRLF line ends, a zero-width space and an emoji in passage and answer, and asserts exact slices of the original strings.
- HTTP: a 9 MB body → 413 `verify/too-large`; both permits held → 503 `verify/busy` with `Retry-After`.
- Batching: for a stub and for `lexical`, `Checker::check` through `Prefetched` equals the unbatched check, with `pairs_batched > 0` and `pairs_live == 0`; an asymmetric stub pins the (claim, premise) order. `OnnxNli::entailment_pairs` is within 0.02 of per-pair `entailment` (an `#[ignore]` test needing the model, run once and recorded in the devlog).
- CLI: JSON in, JSONL in, `--map`, a Ragas row and a DeepEval row without `--map`, `--answer`, `--fail-on` exit 1, invalid line exit 2 with no stdout, missing model exit 3 (`LUMEN_MODELS_DIR` empty, pipeline `verify.model: nli-deberta-v3-xsmall`).
- Zero network: (a) `cargo metadata` test in `lumen-verify` that its normal and dev dependency closure contains no `reqwest`, `hyper`, `tokio`, `ureq`, `h2`, `lumen-models`; (b) CLI test with a recording listener as `HTTP_PROXY`, `HTTPS_PROXY`, `ALL_PROXY` and as the only LLM provider: `lumen verify --answer … --passage …` with `lexical` exits 0, and with `nli-deberta-v3-xsmall` and an empty `LUMEN_MODELS_DIR` exits 3; the listener saw 0 requests in both.
- Status table test covering each §4.3 rule and its examples.
- Names: `DISTRIBUTION == CARGO_PKG_NAME`; `FORMAT` derived.
- Lab: `test_margin.py` on constructed rows (ties, no gain, band edges, contradicted rows dropped, foreign rows kept); `test_verify_input.py` on constructed claims.
- Existing tests: all verify.rs tests move to `claims.rs`; `cargo test --workspace` passes.

### 9.3 Checks

`cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all`; `uv run pytest`, `ruff`, `mypy`; the eval gate as in `.github/workflows/eval-gate.yml` with a fresh `LUMEN_DATA_DIR`. The web is not touched.

## 10. Risks

- **R3 lowers reported scores** for clause-decided sentences. No decision reads them, but the bakeoff and AUROC in later phases will see different numbers. Logged in the devlog and changelog.
- **The margin is fitted on 100 single-labeller rows.** Few rows fall in any band; the fitted `m` may be 0 or noisy. It is labelled exploratory and replaced when Phase 3 data exists.
- **Language heuristic errors.** Code-heavy English answers may have few function words; the 12-word floor and the 5% cut are set low to prefer false "English". Latin-script languages are caught by the second word list, which covers five languages; others (Dutch, Swedish, Polish, and so on) can pass as English. Mixed-language answers are judged as a whole. `limits.md` says so.
- **Throughput baseline noise** on a busy laptop. Measured once, idle, with the machine state recorded; not repeated to fish for a better figure.
- **The auth default breaks a localhost user without keys**: intended (roadmap: token by default); the 401 detail says how to fix it. Creating a key to use `/v1/verify` also makes every `/v1` route and `/mcp` require a key, because the general guard turns on when any key is active; the 401 detail and `api.md` say so, and `LUMEN_VERIFY_OPEN=1` is the single-user alternative.
- **Clause-partial scores below `t_partial`.** R3 reports the failing clause's real score rather than a clamped one; a consumer that infers the verdict from the score alone is wrong for these sentences. `weakest_clause` marks them; the verdict field is authoritative.
- **No per-request timeout on HTTP.** One 200-sentence NLI request can run for tens of seconds. Bounded by the sentence cap, the two-permit semaphore and the rate limiter; a cancellable batch path is later performance work.
- **Batch-dependent NLI scores.** Batched INT8 scores can differ slightly from per-sentence scores (§4.11). The verdict-flip share is measured on the dev claims and recorded; above 2% batching falls back to per-sentence groups.
- **Recorded superset.** Recording with 0.0 scores pairs the real check may not read (windows, clauses and `in_context` for sentences that turn out supported). The waste is counted as `pairs_unused` and is part of the measured throughput.
- **R3 changes engine verdicts** for clause-decided sentences (R3, consequence). The gate may move; the devlog records and explains each change.

## 11. Alternatives considered

- **Keep `verify.rs` in the server and add a thin API.** Rejected: the roadmap requires a crate other projects can depend on without the server's dependency tree.
- **Apply the margin in the engine now.** Rejected for Phase 2 (§4.4): it changes answers and abstention, which the assurance phases own.
- **A language-detection crate (`whatlang`, `lingua`).** Rejected: a new dependency for a binary English check; the heuristic is enough for 0.1 and is listed as a risk.
- **Download the model on first `lumen verify`.** Rejected: a verify command that may silently reach the network is at odds with R12; `lumen pull` already exists.

## 12. Ambiguities resolved

- **A1** Engine adoption of `uncertain`: deferred (§4.4).
- **A2** Interface Q1 offsets: code points at the boundary, bytes inside.
- **A3** Q2 `question`: accepted and used as in the engine (§4.2), not echoed; a documented divergence from the interface draft.
- **A7** Citations select passages only through the `citations` field; tags in the text are stripped (§4.1).
- **A4** Q3 non-factual sentences: rule-based (`content_words` empty).
- **A5** Q4: §4.3.
- **A6** Q5: per backend.

## 13. Acceptance criteria

1. `lumen-verify` exists with R1's dependency rule, proven by test.
2. The engine imports the checker only through the crate; `verify.rs` is gone from the server.
3. Every R has an implementation and a test; §9.1 tests failed on the old code by assertion (recorded in the devlog).
4. `docs/verify-format.md` finalises `lumen-verify/0.1`.
5. T8 and the T11 verification component are registered in the ledger from measured baselines, with label type `measured`, and the T8 kill rule applied.
6. The margin is fitted by §4.6 and recorded with its label type.
7. All checks in §9.3 pass; the quality gate passes; any metric change is explained in the devlog.
8. Docs updated; owner items (name check, a second labeller for the margin set) listed in `docs/devlog/M31.md` with blockers.
9. Ragas and DeepEval rows are read without `--map` (R17); peak RAM is recorded for three backends (R13).
