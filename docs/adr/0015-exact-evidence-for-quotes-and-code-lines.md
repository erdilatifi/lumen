# 0015. Exact evidence: verbatim sentences and whole code lines skip the verifier

Status: accepted (built 2026-11-16)

## Context

The M7 baseline on the frozen dev and held-out splits (`benchmarks/results/m7-baseline-trust.md`) showed two trust problems that came from evidence selection, not from retrieval:

- **rmcp abstains on answerable questions** (28.2% dev, 30.8% held-out). Most answers to these questions sit in source code: a field default, a constant or a signature. The extractive fallback only quoted prose sentences, and an NLI model scores a code line poorly as a premise, so a correct answer quoting code was marked unsupported and the engine abstained.
- **Verification is the slowest local stage after generation** (p50 299 ms on rust-synth, 155 ms on rmcp). Much of what it checks is text the answer copied word for word from a cited source; running NLI on a sentence against itself spends time to learn nothing.

Two text-layer bugs added to the rust-synth false abstains: a rule label such as `r[items.enum.fieldless]` was joined to the sentence below it, and an emphasised term at the start of a wrapped line (`*field-less enum*`) was read as a list marker.

## Decision

1. **Whole code lines are candidates.** The extractive answer may quote at most one complete code line (8 to 160 characters, at least two identifier-like tokens) when its identifier and word overlap with the question clears `CODE_MIN` (0.4); prose needs `PROSE_MIN` (0.25). A line is quoted whole, in backticks, never cut.
2. **Exact quotes are supported by locating them.** A claim that is a single backtick-quoted code line, or a sentence of at least four words that starts with a capital letter, is searched for in the cited chunks, whitespace-collapsed and starting at a word boundary. When found, the claim is `Supported` with score 1.0 and the located span as evidence, and NLI is not run. Without a citation the claim is never supported this way.
3. **Text layer.** Rule labels (`r[...]` lines with no whitespace) and list markers (a marker followed by whitespace) start a new block; `ies` stems to `y`. mdBook include directives (`{{#include ...}}`) are never quoted as code.

## Alternatives

- **A code-aware NLI model.** No small checkpoint in the pinned set reads code; a bake-off would need a new download and a new labelled set.
- **Lower the support threshold for code.** Makes the verifier weaker for all claims that mention code, not only for exact quotes.
- **Fuzzy matching for near-verbatim claims.** An altered number or identifier would pass; the swap guard (M6) exists because NLI already misses those. Exact or nothing keeps the fast path safe.

## Consequences

- A claim that copies a source exactly is always supported, even if it does not answer the question. Relevance is the generator's and the abstain gate's job; the verifier only answers whether the source says it.
- Verify time drops for answers that quote; paraphrased answers cost the same as before.
- The extractive answer can now be a code line, which the web app renders as inline code.

## As built

Held-out, one run against the M7 baseline (`benchmarks/results/m7-heldout.md`, `docs/devlog/M7.md`):

- Verification p50 for answers that quote their sources: 299 ms to 0.6 ms (rust-synth), 143 ms to 0.6 ms (rmcp), with the extractive mock generator. A paraphrasing model gains less.
- rust-synth: false abstains 8.9% to 5.4%; answers citing the gold span 18 to 22; unanswerable answered unchanged (16/18).
- rmcp: false abstains 30.8% to 24.8%, but answers citing gold only 32 to 33. Most newly answered questions quote a declaration line that names the thing asked about without answering it.
- Out-of-scope: 4/45 to 5/45 answered. The new one quotes an exact but irrelevant sentence, the case named under Consequences.

Matching identifiers named in the question against code lines was tried and reverted: on rmcp dev it cut false abstains from 21.5% to 16.8% only by quoting declaration lines, none of which cited gold, and two more unanswerable questions were answered.
