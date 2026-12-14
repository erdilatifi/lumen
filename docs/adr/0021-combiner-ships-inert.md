# 0021: The product combiner module ships without weights

Status: accepted, 2026-12-13. Follows ADR 0020.

## Context

ADR 0020 listed what shipping the stage 5 combiner needs. All three were built: `novel_mass` weighted from the request's own passages, a refit on the product's per-sentence signals, and a Rust port (`crates/lumen-verify/src/combine.rs`) keyed by backend id. On LLM-AggreFact dev, leave one subset out, the fitted model raised AUROC from 0.737 to 0.778. The verdict rule failed its keep rule twice: +1.93 balanced accuracy with one subset at -2.71 (allowed -2), then, in the one redesign, +0.39 with the worst subset at -0.67 (needed +0.5). Rules: `docs/prereg/2026-12-09-ship-combiner.md`, `docs/prereg/2026-12-13-ship-combiner-redesign.md`.

## Decision

No weights file is committed. `combine.rs` has no model for any backend, so verdicts, scores and latency are those of the product before it. `options.signals` emits the per-sentence signals for refitting.

## Consequences

The refit command in `benchmarks/aggrefact/README.md` applies to a new backend, for example a fine-tuned one, under the same keep rule.
