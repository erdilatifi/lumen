# 0012. The live verifier is nli-deberta-v3-xsmall, checked per clause

Status: accepted provisionally (M4); revisit when 100 human labels exist

## Context

The plan picks the verifier by a bake-off: two or three candidates, scored by agreement with human labels (κ) and by CPU latency. If no small model reaches κ ≥ 0.6, the hosted judge takes the offline role and live checks are labelled experimental.

Human labels are the owner's work (`lumen-lab label`). To make the decision now and keep the harness honest, the bake-off ran on 100 claims built from the Rust corpus with labels by construction: exact and trimmed sentences (supported), a sentence joined to a sentence from another document (partial), a sentence with a negated auxiliary or one swapped content word (unsupported), and a sentence from another document (unsupported). Each claim is checked by the same `verify::check` the server runs.

## Result

`benchmarks/results/verifier-bakeoff-construction.md`, Ryzen 7 5700U, int8 ONNX, the server running alongside:

| Verifier | κ 3-class | κ supported vs not | p50 ms | p95 ms |
| --- | --- | --- | --- | --- |
| lexical overlap | 0.35 [0.24, 0.47] | 0.29 [0.18, 0.41] | 1 | 1 |
| nli-deberta-v3-xsmall | 0.73 [0.61, 0.83] | 0.72 [0.58, 0.84] | 316 | 1272 |
| nli-deberta-v3-small | 0.66 [0.54, 0.78] | 0.62 [0.46, 0.76] | 405 | 1590 |

Two changes came out of the first run:

- NLI never returned "partial": a claim half supported and half foreign scores low entailment as a whole. Claims are now split at clause boundaries (`;`, `, and`, `, but`, …) when the whole is not supported; some clauses supported gives partial, all gives supported. Partial accuracy went from 0.00 to 1.00 and 3-class κ from 0.41 to 0.73.
- Premises were scored one ONNX call each. They are now batched in one call, as the reranker already was.

## Decision

- nli-deberta-v3-xsmall is the default verifier: it agrees best and is the fastest NLI candidate. Lexical overlap stays as the fallback when models are unavailable; it cannot see negation or a swapped term and the UI labels it.
- κ ≥ 0.6 is met on construction labels only. The decision is provisional until `lumen-lab bakeoff --claims benchmarks/labels/claims-human.jsonl` runs on 100 human labels; if the small models fall below 0.6 there, the hosted judge takes the offline role as planned.

## Consequences

- The per-sentence budget of 100 ms is missed by about three times at p50. Verification runs off the token path, so answers still stream at full speed; verdicts trail further behind on long answers. Fewer premises per claim and a smaller premise window are the first things to try.
- Swapped content words remain the weak spot for every candidate (0.20 accuracy): a single wrong noun in an otherwise copied sentence still reads as entailed.
