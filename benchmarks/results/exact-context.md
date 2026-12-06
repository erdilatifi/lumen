# Exact assurance: context errors among released quotes (T10)

Commit `8fee701a7b1ab0918c7be62ed65723cfe2c35b67`, rule freeze `529ae3dff765b751ee18aa77f8c58aaff75c51ed`. Pre-registration: `docs/prereg/2026-11-23-exact-context.md`.

| Half | Label type | Released quotes | Decision |
| --- | --- | --- | --- |
| Constructed | constructed | 13 of 70 released quotes were context errors (18.6%; one-sided 95% upper bound 27.9%) | missed |
| Natural | external human-labelled | 1 of 45 released quotes were context errors (2.2%; one-sided 95% upper bound 10.1%) | uninformative: no errors to miss |
| Pooled | pooled across a balanced constructed set and a natural sample; not a population rate | 14 of 115 released quotes were context errors (12.2%; one-sided 95% upper bound 18.4%) | missed |

## Constructed half

- Miss rate: 13 of 100 errors released (13.0%; one-sided 95% upper bound 19.9%).
- Utility: 57 of 100 clean items released (57.0%; floor 50%, 2 dropped clean items counted as held).
- T10 class by the rule alone: missed. T10 here depends on the 50% error prevalence the set was built with.
- Held by cause: {"attribution": 15, "clean": 9, "clean-hard": 32, "condition": 16, "entity": 7, "negation": 16, "partial": 19, "scope": 14}.
- Reasons on held items: {"context_attribution": 29, "context_condition": 5, "context_entity": 14, "context_negation": 47, "context_partial": 61, "context_scope": 28}.
- Dropped at validation: {"answer-span": 1, "passage-span": 1}.

## Natural half

- Base rate: 3 of 142 sampled quotes are labelled context errors (2.1%).
- Errors released: 1 of 3; clean released: 44 of 139.
- T10 class by the rule alone: inconclusive.
- Reasons on held items: {"context_attribution": 7, "context_condition": 11, "context_entity": 32, "context_negation": 23, "context_partial": 77, "context_scope": 25}.

## Secondary: every released fit sentence

- Sentences: 1 of 206 released sentences are labelled context errors (0.5%; descriptive, sentences of one group are not independent).
- Groups: 1 of 71 groups with a released sentence have a released labelled error (1.4%; one-sided 95% upper bound 6.5%).

## Parity

- Rust and Python agree on 340 of 340 items.
- Failures: none.
