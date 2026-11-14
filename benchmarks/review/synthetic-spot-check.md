# Synthetic test sets: automated pre-review

**This is an automated pre-review, not the human review.** It was produced by a script plus a reading pass by a coding assistant on 2026-11-14. The plan's requirement ("at least 10% reviewed by hand, with the rejection rate recorded") is still open and belongs to the owner; see `docs/HUMAN-TASKS.md`. Verdicts below are proposals to accept, fix or reject in Lab → Test sets.

## Method

- Sample: 10% of each set, stratified by kind (ceil of 10% per kind), ordered by SHA-256 of the case id, so the same sample comes back on rerun.
- Programmatic checks on every sampled span: in bounds and non-empty, equal to its stored anchor, starts and ends on a word and sentence boundary, not a heading, table or code line, share of the generator's own answer words found in the span, two distinct spans for multi-hop, no spans for unanswerable. Unanswerable questions were also run through hybrid retrieval and the top three chunks read.
- Reading: every sampled question was read against its span and about 300 characters of surrounding source, and judged on one question: does the gold span, on its own, answer the question?
- Whole-set checks (all 300 cases): spans that start or end inside a word, multi-hop cases whose two spans sit in one document, multi-hop questions phrased as two questions (`?…?` or `, and what/how/which…`).

The sentence-boundary checks are noisy on code: a doc comment or a signature is a legitimate gold span but fails them. They were used to pick what to read, not as verdicts.

## rmcp-synth-300

Generator: Gemini `gemini-3.5-flash-lite`, 300 cases (120 factual, 90 paraphrased, 60 multi-hop, 30 unanswerable). Filters rejected 93 candidates on the way: 66 quotes not found in the source, 15 copied wording, 9 near-duplicates, 3 unparseable replies.

### Sample verdicts (30 cases)

| Verdict | Cases | Share |
| --- | --- | --- |
| Accept | 18 | 60% |
| Accept after fixing the span | 6 | 20% |
| Accept after changing the kind | 2 | 7% |
| Reject | 3 | 10% |
| Owner decides | 1 | 3% |

Proposed rejections:

| Case id | Kind | Reason |
| --- | --- | --- |
| `01a1da583f2d70ac8eff539cb3fddbb4` | multi_hop | Two unrelated questions joined by "and" (a serde error variant, and an example chat model); nothing connects the two spans. |
| `01a1da583fc974ac87764eb58300ef52` | multi_hop | Two unrelated questions joined by "and" (issuer change, SSE backoff cap); the second span is also cut off mid-sentence. |
| `01a1da58400d73559e5dbf857be6a357` | unanswerable | Answerable: `header_mismatch_jsonrpc_response` returns `StatusCode::BAD_REQUEST`, and a test asserts it. |

Spans to fix (the question is good, the span misses the answer or is cut off):

| Case id | Problem |
| --- | --- |
| `01a1da583e7276bc83550eb65e73bdca` | Span ends at "long-running w"; extend to the end of the comment sentence. |
| `01a1da583eb175408421af436aaf1942` | Span ends after "invalidated on either"; extend through "path." |
| `01a1da583e9976c987739e3c622e323c` | Span is the `is_sha256_digest` signature only; the criteria (prefix, 64 lowercase hex) are in the preceding doc line and the body. |
| `01a1da583ef97625ab00d412c83f6d70` | Span is the doc comment; the method name `new` is on the next line. |
| `01a1da583e9677059c0a834ee602e470` | Span is the doc comment; the method name `with_instructions` is on the next line. |
| `01a1da583f6a713e876611e628cd3f50` | Skill-limit span omits the value; extend to `SKILL_BYTE_LIMIT: u64 = 16 * 1024 * 1024`. |

Kind changes: `01a1da583f6d71d09b59be1ed7e679cb` (both spans are adjacent lines of one doc comment; factual, not multi-hop) and `01a1da583f7375dba91f93b3c885f590` (two independent facts joined by "or"; split or reject).

Owner decides: `01a1da58400d73559e5dbf6df2661915` asks for "the exact JSON schema structure returned by `skills/list`". The corpus gives the result type (`ListSkillsResult { skills: Vec<Skill> }`) but no literal schema, so it is partly answerable.

Weak but acceptable: `01a1da583e0e7447bcd6e3a7d1d94e11` asks for a test-only helper (`raw_rs2`); `01a1da583f75758693ff38a4918ca093` is a contrived "which spec version do both mention" join.

### Whole-set findings

| Check | Count |
| --- | --- |
| Gold spans | 364 |
| Span ends inside a word | 12 |
| Span starts inside a word | 4 |
| Span crosses `///`, `//` or `#`-prefixed lines | 31 |
| Multi-hop with both spans in one document | 7 of 60 |
| Multi-hop phrased as two questions (heuristic) | 33 of 60 |

## rust-synth-300

300 cases (120 factual, 90 paraphrased, 60 multi-hop, 30 unanswerable). Filters rejected 143 candidates: 120 quotes not found in the source, 18 copied wording, 5 near-duplicates.

**Three generators, by kind.** The run on Groq `qwen/qwen3.8-27b` reached 216 cases and then hit Groq's free-tier cap of 200,000 tokens per day, after which it made one call every 5–15 minutes. Generation is deterministic (seeded passage order, cached replies), so the run was replayed from Groq's cache, which rebuilt the same 216 cases exactly, and only the uncached calls went to the next provider. Gemini's free tier then stopped at its 500 requests per day, and OpenRouter wrote the last five.

| Kind | Groq `qwen/qwen3.8-27b` | Gemini `gemini-3.5-flash-lite` | OpenRouter `nvidia/nemotron-3-ultra-550b-a55b:free` |
| --- | --- | --- | --- |
| factual | 120 | | |
| paraphrased | 90 | | |
| multi_hop | 6 | 54 | |
| unanswerable | | 25 | 5 |

Kind and generator are confounded: any per-kind comparison between the two sets, or between kinds within this set, also compares generators.

### Sample verdicts (30 cases)

| Verdict | Cases | Share |
| --- | --- | --- |
| Accept | 16 | 53% |
| Accept after fixing the span | 6 | 20% |
| Accept after changing the kind | 1 | 3% |
| Reject | 6 | 20% |
| Owner decides | 1 | 3% |

By kind, factual and paraphrased hold up (15 of 21 accepted as they are, the rest need a span fix); multi-hop does not (5 of 6 rejected).

Proposed rejections:

| Case id | Kind | Reason |
| --- | --- | --- |
| `01a1da708a247558b42fcdb6920b7809` | multi_hop | Two unrelated questions (warning boxes in the Reference, s390x target features). |
| `01a1da708a21755cba993c2976f5efab` | multi_hop | Two unrelated topics (integer literal evaluation, string indexing) forced into a "contrast". |
| `01a1da708a2675829bcb9bedbe7d4ae5` | multi_hop | Two unrelated questions (borrow temporaries, edition 2024 reference patterns). |
| `01a1da708a2675829bcb9bec1c2efde1` | multi_hop | Vague question; neither span answers it ("Rust's type system and ownership rules greatly assist…"). |
| `01a1da708a2276bda74ddc9e0a6243ef` | multi_hop | Two unrelated questions (unsafe block size, type of a `while` expression). |
| `01a1da708a27775bb2755c57e5954d1e` | unanswerable | Answerable: chapter 12 reads the first argument from index 1 of the collected vector. |

Spans to fix:

| Case id | Problem |
| --- | --- |
| `01a1da7089f07446873faad9f972448c` | Asks for the order of scope kinds; the span is only the sentence that introduces the list. |
| `01a1da7089de725b97a072e4e5d3747c` | Asks for the categories of types; the span is "The list of types is:" without the list. |
| `01a1da708a0073aba576a8c8ac7837e5` | Asks for the issues of concurrent execution; the span is one of three list items. |
| `01a1da7089e77704a37e130b016a9621` | Code comment cut off at "const paramet". |
| `01a1da7089f27462a491b277a20f51fb` | Span starts one character late ("et SEP\_SET"), from Markdown escapes in the source. |
| `01a1da708a0d7774a35460d1af72d092` | Span starts one character late ("ox<T>"), the opening backtick and `B` dropped. |

Kind change: `01a1da708a257251b7ac9607403e7cc1` (both spans in one section of one chapter; factual).

Owner decides: `01a1da708a27775bb2755c560b492571` asks whether match guards work in `if let` and `while let` in edition 2024. The Reference documents `let` inside match guards, which a reader may take as an answer.

Two of the five OpenRouter unanswerable questions are in the sample, and both have a problem; the other three were not read.

### Whole-set findings

| Check | Count |
| --- | --- |
| Gold spans | 358 |
| Span ends inside a word | 5 |
| Span starts inside a word | 5 |
| Multi-hop with both spans in one document | 10 of 60 |
| Multi-hop phrased as two questions (heuristic) | 40 of 60 (all 6 from Groq, 34 of 54 from Gemini) |

## Both sets together

| | rmcp | rust | Total |
| --- | --- | --- | --- |
| Sampled | 30 | 30 | 60 |
| Accept as is | 18 | 16 | 34 |
| Fix span or kind | 8 | 7 | 15 |
| Reject | 3 | 6 | 9 |
| Owner decides | 1 | 1 | 2 |

Proposed rejection rate in the sample: 15% (9 of 60, 95% Wilson interval 8–26%). Including the cases that need a fix, 40% of sampled cases need some change before they are good gold data. Multi-hop accounts for 7 of the 9 proposed rejections.

### Causes worth fixing in the generator

1. **Truncated spans on prefixed lines.** When a quoted sentence runs across `///` comment lines, the exact match fails (the model drops the prefixes) and the fuzzy fallback in `testset.locate` sets the span length to the quote length. The source is longer by the prefixes, so the span ends early. Matching on text with comment prefixes stripped, then mapping back to offsets, would fix it.
2. **Doc comment without the item.** Quotes of a doc comment leave out the signature line that names the item. Extending a span that ends at a doc comment to the next code line would cover most cases.
3. **Multi-hop as two questions.** The multi-hop prompt asks for a question "whose answer needs both passages together", but over half of the questions glue two unrelated asks. A filter that rejects multi-hop questions with two question marks or a ", and what/how" clause would remove most of them; a stricter alternative is to pick the second passage by retrieval from the first, so the two are related.
4. **Unanswerable check.** Unanswerable questions are not checked against the corpus; one in each sample is answerable. Asking a second model whether the top hybrid hits answer the question, and rejecting on yes, would catch both.
5. **List lead-ins.** In prose, the model quotes the sentence that introduces a list ("The list of types is:") instead of the list. A span that ends with a colon should be extended through the list that follows.
6. **Markdown escapes.** Quotes come back without escapes or backticks (`SEP_SET` for `SEP\_SET`), the exact match fails and the fuzzy match starts one character late. Normalising escapes and backticks before matching would fix it.

The multi-hop share matters for the numbers: in `rmcp-synth-stage1`, multi-hop recall is 0.505 against 0.864 for factual and 0.749 for paraphrased (`code/hybrid`), so the glued questions pull the headline recall down.
