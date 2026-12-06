# Verifier uncertain margin (Phase 2, spec §4.6)

Label type: human-labelled (owner, single labeller, raw). Exploratory: the rule was written after `docs/strategy/audit.md` reported that NLI "supported" verdicts below 0.8 were 3 of 3 wrong, so the fit is not blind.

Data: `benchmarks/labels/claims-human.jsonl`, 100 development claims (35 supported, 4 partial, 61 unsupported). No frozen held-out split was read.

Scores: `lumen lab verify-bench benchmarks/labels/claims-human.jsonl --verifiers lexical,nli-deberta-v3-xsmall --out vb.jsonl` on the release build of the Phase 2 branch, then `lumen-lab margin --scores vb.jsonl`. 16 rows per backend have `contradicted: true` and are dropped.

A sentence that is guarded `Supported`, is not a verbatim quote, and scores in `[t, t + m)` is reported as `uncertain` with reason `low_margin`. Bad means a human label of unsupported or partial; good means a human label of supported. The chosen `m` maximises bad − good; ties go to the smaller `m`. If the best gain is below 3, `m` is 0.

## Result

| Verifier | t | m | Band rows | Bad | Good | At grid edge |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| lexical | 0.60 | 0.30 | 12 | 11 | 1 | no |
| nli-deberta-v3-xsmall | 0.50 | 0.45 | 4 | 4 | 0 | yes |

## Band counts per margin (bad/good)

| m | 0.00 | 0.05 | 0.10 | 0.15 | 0.20 | 0.25 | 0.30 | 0.35 | 0.40 | 0.45 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| lexical | 0/0 | 5/0 | 9/1 | 9/1 | 9/1 | 10/1 | 11/1 | 11/1 | 11/2 | 15/16 |
| nli-deberta-v3-xsmall | 0/0 | 0/0 | 0/0 | 0/0 | 1/0 | 2/0 | 2/0 | 3/0 | 3/0 | 4/0 |

## Reading

- The xsmall margin sits at the grid edge and rests on 4 rows. It is a small-sample, exploratory default, not a calibrated value; a larger labelled set may move it.
- Other NLI backends (`nli-deberta-v3-small`, the fp32 variants) use the xsmall value; they were not fitted.
- The constants live in `crates/lumen-verify/src/margin.rs` (`LEXICAL`, `NLI`).
