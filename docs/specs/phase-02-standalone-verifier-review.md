# Phase 2 specification review

Isolated reviewer passes over `docs/specs/phase-02-standalone-verifier.md`. Each pass saw only the spec and the repository. Findings were written as Issue → Why → Scenario → Change; the table keeps the issue and how the next draft resolved it.

## Goldfish pass 1 (draft 1): 5/10

| # | Issue | Resolution in draft 2 |
| --- | --- | --- |
| 1 | R3 covered only the all-clauses-held case; a clause-decided sentence kept whole-sentence evidence, which is empty when the whole-sentence score is below `t_partial`, so a supported sentence could ship with no evidence and spurious `unmatched` tokens | R3 defines "clause-decided", sets the score to the weakest clause for supported and partial, and takes evidence and `unmatched` from each clause's best premise; §9.1 tests 1–2 cover both verdicts. The partial score is not clamped to the verdict band (a measurement is not invented); risk recorded in §10 |
| 2 | `Engine::verifier` falls back to `lexical` on any load error and `load_verifier` downloads missing models, so the 503 was unreachable and the route could reach the network | New `Engine::strict_verifier`: checks `download::present`, ignores a cached fallback, never downloads; 503 otherwise. §9.1 test 8 |
| 3 | Tests for new types (`Checker`, `Reason`) cannot fail on old code except by compile error | §9.1 adds a committed red skeleton (all `unsupported`, no reasons); tests 3–8 fail against it by assertion, recorded in the devlog |
| 4 | `assess`/`contradiction` derive `cited` from `[S\d+]` tags and `verbatim` returns `None` without citations, so uncited verbatim quotes were never `Quoted` | `assess_cited` / `contradiction_cited` take explicit ids; uncited sentences pass every passage id; tags are stripped. §4.1 and §9.1 test 5 |
| 5 | "Batched" T8 baseline but no batching across sentences | R13 and §10 state the path batches premises per sentence only; the ledger text says so |
| 6 | Format omitted `id`, `question`; `revision` type mismatch; `offset` unused; `question` effect contradicted the interface | §4.2 lists all top-level fields; `id` echoed; `question` used as in the engine (documented divergence, A3); `source`/`revision` echoed as strings; `offset` returned as `source_start`/`source_end` |
| 7 | Margin rule called pre-registered though written after audit.md:80; grid edge; score < 1.0 as quote proxy; tiny gains; foreign rows | §4.6 labelled exploratory with the reason; grid to 0.45 with an edge flag; `status != quoted` from a new bench field; minimum gain 3; `foreign` rows dropped |
| 8 | Runtime zero-network test only exercised `lexical`; `HF_ENDPOINT` not read | R12 adds the absent-model case (exit 3, 0 requests); `HF_ENDPOINT` dropped; metadata test also forbids `lumen-models` |
| 9 | R1 omitted `utoipa` and `hex`; synthetic `Chunk`/`Source` fields unspecified | R1 lists both; §4.2 gives every field |
| 10 | Status gap (unsupported + uncertain → partial); `verified_text` semantics; `number_mismatch` ignored number words | Rule 4 is "no checkable sentence supported or partial", with examples; `verified_text` is a new function over report verdicts; `number_mismatch` uses `numbers()` or `NUMBER_WORDS` |
| 11 | No cost bound on HTTP; byte limit above 8 MB gives a plain 413 | Two-permit semaphore; `max_bytes` clamped to 8 MB; no timeout (blocking ONNX cannot be cancelled), accepted in §10 |

## Goldfish pass 2 (draft 2): 6/10

| # | Issue | Resolution in draft 3 |
| --- | --- | --- |
| 1 | "Clause-decided" was defined as "the fallback changes the verdict", which excludes a whole-sentence Partial that stays Partial though its score and evidence come from clauses | R3 defines it by inputs: whole verdict not Supported, more than one clause, at least one clause held |
| 2 | Clause evidence order, deduplication and truncation were unspecified, so `guard` and `cited` could read different premises run to run | Evidence is each held clause's best premise, sorted by score descending (ties by premise order), deduplicated by span, truncated to 2; failing clauses add none; `cited` uses the first span |
| 3 | Clause evidence changes `unmatched` and so `guard`'s verdict; the spec still said only the score changes in the engine | R3 consequence paragraph; R16, §6, §8 and §10 say verdict, status, evidence and `unmatched` can change for clause-decided sentences, and the devlog records gate changes |
| 4 | Moved tests use `LexicalVerifier`, which forces a `lumen-models` dev-dependency against R1 | `LexicalVerifier` moves to `lumen_core::lexical` and `lumen-models` re-exports it; the metadata test covers normal and dev dependencies |
| 5 | The roadmap's G8 asks for a batched baseline; the spec measured an unbatched path and applied the kill rule to it | `Verifier::entailment_pairs` (default per pair, `OnnxNli` one `pair_logits` call); §4.11 batches the whole-sentence round across sentences; T8 measured on that path |
| 6 | `DISTRIBUTION` and `FORMAT` could drift as two literals | One `macro_rules! distribution`; `FORMAT = concat!(distribution!(), "/0.1")` |
| 7 | Offsets over CRLF, zero-width and astral characters were unspecified, so quotes might not be substrings of the caller's text | Text used as given with no normalisation; a CRLF + zero-width space + emoji test asserts exact slices |
| 8 | Owner and timing of `backend_sha256` hashing unspecified (hashing a model file on the async runtime) | Server hashes in `spawn_blocking` on first load into a map beside the verifier cache; the CLI hashes after `present` |
| 9 | `Stale` and missing status had no verdict mapping | Mapped to `unsupported`, noted as unreachable in standalone |
| 10 | `number_mismatch` used `numbers()`, which returns nothing for the bare normalised tokens `unmatched()` yields; one-digit swaps never reach `swapped()` | `is_number_token` rule; digit swaps come from the conflicting-number rule of `contradiction_cited`, run first; `limits.md` says so; test 4 covers a digit swap and a word swap |
| 11 | A contradicted sentence could carry no reason | `entity_mismatch` is the fallback for contradicted sentences without a number or negation reason |
| 12 | Margin fit included rows the standalone checker reports as contradicted | Bench rows gain `contradicted`; the fit drops them |
| 13 | The 50 function words and the precedence of `unsupported_language` over `not_checkable` were unspecified | List committed in the spec and `language.rs` with a length test; precedence stated |
| 14 | A body over axum's 8 MB limit returns a plain-text 413 before the handler runs | Handler takes `Result<Bytes, BytesRejection>` and maps a length-limit rejection to `verify/too-large`; 9 MB test |
| 15 | Auth test set `LUMEN_VERIFY_OPEN` in the process environment (racy across tests); tests 1–2 targeted the pre-skeleton commit; no test for clause evidence clearing `unmatched` | `ServerConfig.verify_open` set in tests; tests 1–2 run against the red skeleton with ordered asserts; test 9 added |

## Goldfish pass 3 (draft 3): 6/10

Pass 3 was the last pass allowed. Every finding is resolved in draft 4 (final); none is left as an accepted risk without a measurement.

| # | Issue | Resolution in draft 4 |
| --- | --- | --- |
| 1 | The fit dropped `construction: foreign` rows on the false premise that R8 flags them; they are English claims from a different passage, 9 of 10 labelled unsupported | §4.6 keeps them; `margin.py` no longer excludes any construction; the test now asserts foreign rows are kept |
| 2 | "Thanks!" has a content word, so the `not_checkable` rule and test 4 contradicted each other; "It is 42." was wrongly not checkable | `not_checkable` = no content word and no number token, or a committed `SOCIAL` phrase; test 4 adds "It is 42." as checked |
| 3 | A 1.0 recorder requests only the closest premises; windows, `in_context` and clauses ran live, so T8 would measure a mostly unbatched path | Recorder returns 0.0, which takes every score-dependent branch and records a superset; `pairs_live == 0` asserted; waste counted as `pairs_unused` |
| 4 | Batched INT8 NLI scores depend on the batch (dynamic quantisation, padding), so "batched equals unbatched" is false for NLI; pair order not pinned | Equality claimed only for deterministic backends; ONNX tolerance 0.02 in an `#[ignore]` test; verdict-flip share measured on the 100 dev claims and recorded, with a 2% fallback rule; asymmetric stub pins (claim, premise) order |
| 5 | R5 applied the margin to any non-quoted sentence, §4.4 only to `Entailed` | R5 reworded to the `Entailed` status |
| 6 | §4.10 wrote two literals against R14's single macro | §4.10 shows the macro and `concat!` |
| 7 | Contradicted reasons needed data `ClaimCheck` did not keep; an unrelated unmatched number could mislabel a name swap | `ClaimCheck.contradictions: Vec<Contradiction>` (`#[serde(skip)]`) set by `contradiction_cited` and `guard`; reasons read from it; test 4 adds the name-swap-with-number case |
| 8 | Baseline input was unspecified, so T8 and T11 were unreproducible and could be inflated by the mix | §4.12: committed `single.jsonl` (100) and `five.jsonl` (20 × 5) from a committed generator; per-status mix reported |
| 9 | `PeakWorkingSet64` after `WaitForExit` fails or is stale on Windows PowerShell 5.1 | Poll with `Refresh()` every 100 ms while running, keep the last value |
| 10 | G9 asks for RAM per backend; G6 asks for format sniffing | RAM for `lexical`, xsmall and xsmall-fp32; R17 sniffs Ragas and DeepEval rows in the CLI |
| 11 | The English function-word rule almost never fires on Latin-script languages | Second rule against a committed list of German, Spanish, French, Italian and Portuguese function words; untagged de/es/fr tests; remaining languages listed in `limits.md` |
| 12 | The behaviour of a third concurrent request was unspecified | `try_acquire_owned`; 503 `verify/busy` with `Retry-After: 1`; test |
| 13 | Creating a key for `/v1/verify` makes every `/v1` route and `/mcp` require a key, unmentioned | Stated in the 401 detail, `api.md` and §10; `LUMEN_VERIFY_OPEN=1` named as the single-user alternative |
