# 0012. The live verifier is nli-deberta-v3-xsmall, checked per clause

Status: accepted (M4, confirmed on 100 human labels on 2026-11-20)

## Context

The plan picks the verifier by a bake-off: two or three candidates, scored by agreement with human labels (κ) and by CPU latency. If no small model reaches κ ≥ 0.6, the hosted judge takes the offline role and live checks are labelled experimental.

Human labels are the owner's work (`lumen-lab label`). To make the decision now and keep the harness honest, the bake-off ran on 100 claims built from the Rust corpus with labels by construction: exact and trimmed sentences (supported), a sentence joined to a sentence from another document (partial), a sentence with a negated auxiliary or one swapped content word (unsupported), and a sentence from another document (unsupported). Each claim is checked by the same `verify::check` the server runs.

## Result

`benchmarks/results/verifier-bakeoff-construction.md`, Ryzen 7 5700U, int8 ONNX, the server running alongside:

| Verifier | κ 3-class | κ supported vs not | p50 ms | p95 ms |
| --- | --- | --- | --- | --- |
| lexical overlap | 0.35 [0.24, 0.47] | 0.29 [0.18, 0.41] | 1 | 1 |
| nli-deberta-v3-xsmall | 0.70 [0.58, 0.81] | 0.74 [0.60, 0.87] | 191 | 707 |
| nli-deberta-v3-small | 0.66 [0.54, 0.78] | 0.64 [0.49, 0.78] | 209 | 813 |

Two changes came out of the first run:

- NLI never returned "partial": a claim half supported and half foreign scores low entailment as a whole. Claims are now split at clause boundaries (`;`, `, and`, `, but`, …) when the whole is not supported; some clauses supported gives partial, all gives supported. Partial accuracy went from 0.00 to 1.00 and 3-class κ from 0.41 to 0.73.
- Premises were scored one ONNX call each. They are now batched in one call, as the reranker already was. (Reversed in M54: padded batches change INT8 scores and are slower on CPU, so each pair is one call again.)

A third change came later: each claim is checked against the 3 lexically closest premise sentences instead of 6. Run back to back on the same machine, xsmall went from 432–477 ms to 139–180 ms at p50 and from 1.8–2.1 s to 0.56–0.81 s at p95; κ 3-class moved from 0.73 to 0.70 and binary κ from 0.72 to 0.74, both well inside their intervals. The table above is with 3 premises.

## Decision

- nli-deberta-v3-xsmall is the default verifier: it agrees best and is the fastest NLI candidate. Lexical overlap runs only when `verify.model` is `lexical`; it cannot see negation or a swapped term and the UI labels it. It was at first also the fallback for a verifier that did not load. That was removed on 2026-12-22: a missing or failing verifier made answers look checked by the configured model when they were not, so it now fails the request (`verify/backend-failed`, or a `failed` status for a streamed answer).
- κ ≥ 0.6 is met on construction labels, on a blind labelling by an LLM (xsmall 0.68 [0.56, 0.80], `benchmarks/results/verifier-bakeoff-llm.md`) and on 100 human labels after adjudication against the written rules: xsmall 0.68 [0.56, 0.79] over three classes and 0.74 [0.60, 0.87] for supported vs not (`benchmarks/results/verifier-bakeoff-human-adjudicated.md`, `docs/devlog/M4.md`). On the raw hand labels 3-class κ is 0.42 and binary κ 0.70; 16 of the 24 corrections apply the partial rule to joined claims. The decision stands and the hosted judge stays an offline reference (κ 0.83 on the same labels).

## Consequences

- The per-sentence budget of 100 ms is still missed at p50 (191 ms), and the tail comes from clause re-checks. Verification runs off the token path, so answers still stream at full speed; verdicts trail further behind on long answers. That lever was tried: re-checking clauses only against the premises that scored highest for the whole claim. Run alternately with the current code on an otherwise idle machine, p50 stayed at 110–140 ms and p95 fell from about 475 ms to about 400 ms with the top 2 premises, but 3-class κ fell from 0.70 to 0.61 and partial accuracy from 1.00 to 0.70: a joined claim draws its clauses from different premises. With the top premise only, κ fell to 0.54. The change was not kept (`benchmarks/results/a6-verify-before.md`, `a6-verify-after.md`). On an idle machine p50 is within 20–40 ms of the 100 ms budget; the earlier 191 ms was measured with other jobs on the CPU.
- Swapped content words remain the weak spot for every candidate (0.07–0.20 accuracy): a single wrong noun in an otherwise copied sentence still reads as entailed. The hosted judge shares it, passing 9 of 15 swapped claims on the human labels.
