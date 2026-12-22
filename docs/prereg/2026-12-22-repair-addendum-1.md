# Repair, addendum 1: what counts as a technical failure

Dated 2026-12-22. Written before the practice run and before any answer was generated. It says how the harness in `python/lumen_lab/repair` applies the "Technical failures" rule of `2026-12-22-repair.md`. It changes no bar, budget, question, seed or stopping rule. The addendum that names the commit and the settings for the practice run is a later one.

## The checker

The server can hide a broken checker in two ways. If the checker does not load for a question, the server uses the lexical checker and only logs a warning. If the checker fails on one sentence, the score becomes zero and the sentence counts as not supported.

1. Each fresh server gets one request to `/v1/verify` before its first question. This route has no fallback. The reply must name the checker of the default pipeline and hold a score above zero for a sentence that is not a copy of its passage. The checker loaded here is the one the questions then use.
2. The first verdict of every sentence must be the same in all arms, because the draft and the passages are the same. The `drop` arm runs first and is the reference. If another arm differs, that step has failed (`verdicts_differ`) and is tried twice more under the normal rule. `settle` compares the arms again and gives no result if any kept question differs.
3. The practice run must show that verdicts repeat exactly. The harness records every failed try, also one that a later try or a restart repaired, and `settle` reports them by step and reason as `failed_tries`, apart from the removed questions. If `failed_tries` holds any `verdicts_differ`, the scored run does not start until the cause is found and named in an addendum.

Not covered: an error that the server hides in the same way in every arm, and an error while a repair candidate or its relevance is scored. The second one rejects the candidate, so it can only lower the number of repairs.

## Repairs and the time budget

4. A repair that ends on its budget is a result, whether its request was still running or its reply was cut at the token limit.
5. There is one exception. If the request behind it fails at the generator, even after the budget ended, the question has a technical failure (`generator_failed`). No reply was stored, so the other arm could not get the same one.
6. A reply cut at the token limit explains only the attempt that made that call. Any other attempt without a reply is a technical failure.

## Drafts cut at the token limit

7. A draft that reaches the limit of 512 tokens is a technical failure (`draft_cut`). The proxy refuses it, and the server would then answer with its extractive text, which is not a draft of the generator.
8. The seed is fixed, so the two further tries will probably be cut too. Such questions are then removed and count towards the 2%. The practice run reports their number on its own. The limit of 512 is the product default and is not raised to save questions.

## Servers that do not start

9. A server that does not start, does not pass the check in rule 1, or leaves the generator busy for more than 900 seconds stops the shard. This is a crash of the run and not a failure of one question. The rule of two restarts from the stored drafts and records applies.
10. The error names the kind of failure and the exit code. It never holds text from the server log, because CI logs are public.
