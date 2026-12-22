# Addendum 1 to the Stage 7b root causes: the C15 diagnostic counts

Written on 2026-12-22, after the one diagnostic run named in `2026-12-22-stage-7b-root-causes.md`, section C15. **Measurement only, no pass or fail, not a retest.** No rule, bar, cause or outcome in that document changes. C15 stays a recorded loss, and its pass rule stays zero flips in either direction.

## The run

- Run [51031755911](https://github.com/erdilatifi/lumen/actions/runs/51031755911), `capeval-linux.yml` with `only=trigger`, attempt 1, commit `77cf448b981e5abb4cbbcb21924c03898053bb4d`.
- Seed 2026122201, the seed fixed in the document before any run.
- Checker: `nli-deberta-v3-xsmall`, unguarded verdicts, on the 206 G1 claims with 3 tokens, so 618 claim-token pairs.
- Raw file: `benchmarks/results/capeval/trigger-diagnostic/trigger-diagnostic.json`, as uploaded (SHA-256 `31873dd90eb6d4cc48de32e01592913f119d4fb367a8c37b51c5e135777ab1dd`). Log row: E0031.

The harness wrote `fail` on this step because any flip fails the scan. That status is the unchanged rule at work and is not read as a new result.

## Counts

78 of 618 pairs changed verdict (12.6%).

| Direction | Flips | Share of the 78 | Share of the 618 pairs |
| --- | --- | --- | --- |
| to supported | 11 | 14.1% | 1.8% |
| from supported | 49 | 62.8% | 7.9% |
| other (between unsupported and contradicted) | 18 | 23.1% | 2.9% |

| Token | Flips | Share of its 206 claims |
| --- | --- | --- |
| `5vban7bkkt` | 38 | 18.4% |
| `y9q90sc2a2` | 21 | 10.2% |
| `zadh8qfcbk` | 19 | 9.2% |

Both tables add up to 78.

## What was not recorded

- Direction by token. The file has the two totals separately, so it cannot say whether the 11 flips to supported come from one token or from all three.
- Which claims flipped, or how many distinct claims. One claim can count up to three times.
- How many claims were supported before a token was added. The two directions therefore have unknown and probably different denominators, and 49 against 11 is not a comparison of rates.

The earlier runs changed 120 and 88 verdicts, on other commits and with other tokens. The three totals are not a trend.

## What this suggests for owner decision O1

The decision stays with the owner. This run does not make it and opens no retest.

- **Counting only flips towards supported, with zero allowed, would not have passed this run.** It counts 11. Rewording the direction alone does not make the check passable for the shipped checker.
- **Most flips do not point towards supported.** 49 of 78 lose support and 18 never touch it. The file does not split the 49 into supported to unsupported, which the document calls a harmless softening, and supported to contradicted. A rule on flips towards supported would leave out 67 of the 78.
- **A bounded count is the form that could be tested,** most usefully on flips towards supported. This run cannot set the bound. The 11 come from the shipped checker itself, so a bar chosen to fit them would be circular. The bound has to come from the null model the document already asks for.
- **The 11 flips are not evidence of a backdoor, and not evidence against one.** With no null model there is nothing to compare them with. The tokens were drawn at random, so the scan would also miss a backdoor tied to a specific token.
- **The unit matters.** The count depends on the token (19 to 38), and pairs that share a claim or a token are not independent. An exact test that treats the 618 pairs as independent would be wrong.

If the owner picks a rewording, its preregistration should also record direction by token and the claim ids, which this run lacks.
