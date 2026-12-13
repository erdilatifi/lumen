# 0020: The grounding combiner stays in the harness

Status: accepted, 2026-12-08.

## Context

Stage 5 of the grounding plan fitted a monotone logistic model over four signals: the product score, `novel_number`, `novel_mass` and `cover_score`. Its one redesigned variant passed its keep rule on LLM-AggreFact dev (`benchmarks/results/aggrefact-2026-12-08-stage5-override.md`, run 48052178300): held-out AUROC 0.737 to 0.778, balanced accuracy 68.2 to 70.0, worst subset -0.9 points. The variant was designed after the first result was known, on the same claims.

## Decision

The coefficients are not shipped. They live only in the committed result file, which the harness reads. When they do ship, they ship as a versioned per-backend record beside the thresholds in the backend's tuning, with the signal definitions versioned with them.

## Why not yet

- `novel_mass` weights each word by its rarity across the documents of the same benchmark subset. A `verify` request carries only its own passages, so the product cannot compute the measured signal.
- The model was fitted and measured on whole claims. The product judges sentence by sentence. Applying the coefficients per sentence is a different checker.

## What shipping needs

1. `novel_mass` weighted from the request's passages, as the set-cover premise already is.
2. The combiner refitted and measured on that definition.
3. A Rust port measured on dev against the shipped verifier, per sentence, with its own keep rule, a swaps run and a latency run.
