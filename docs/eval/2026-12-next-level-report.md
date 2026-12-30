# Next-level report, December 2026 (draft)

**Status: draft.** Several results this report needs do not exist yet. They are listed under [Not measured](#not-measured). Every number below comes from a file committed to this repository. A "claim" link points to its row in the [claims ledger](../claims-ledger.md), which also states its limits.

## Summary

The next-level work built most of what it set out to build. It did not show that Lumen's checker is more accurate than the published ones: it is less accurate on LLM-AggreFact, and nothing trained since has replaced it. Lumen is ahead on speed against those checkers, which predates this work, and the new drift monitor detects changes better than the method it was compared with, on constructed streams. The monitor is not used by the product.

| Capability evaluation, scored ([verdict](../../benchmarks/results/capeval/VERDICT.md)) | Count |
| --- | --- |
| Capabilities that pass every conformance check | 18 of 19 built |
| Efficacy hypotheses that pass / fail | 2 / 7 |
| Comparisons with the best free rival: Lumen beats | 0 of 9 |
| Matches | 2 |
| Trails | 2 |
| Inconclusive | 2 |
| No signal (the test could not separate the arms) | 3 |

Conformance says that a part does what its design says. It does not say that the part helps.

## Wins

| Result | Figure | Limits | Source |
| --- | --- | --- | --- |
| Checker speed against published checkers, CPU, p50 per claim | Lumen 0.19 s, HHEM 0.73 s, MiniCheck-RoBERTa-L 2.50 s, MiniCheck-Flan-T5-L 2.76 s | Runners differ in CPU model. All three rivals are more accurate | [claim 82](../claims-ledger.md#claim-82) |
| New drift monitor against retuned CUSUM, detection | 44 wins, 20 ties, 0 losses in 64 changed cells; the preregistered rule passes | Constructed streams. Not used by the server or command line. It loses on delay, below | [drift 6b](../../benchmarks/results/drift-6b/README.md) |
| Retrieval on 60 real questions | recall@2k 0.848, 0.094 over the stock baseline, p 0.033 | Who chose the gold spans is not recorded | [claim 3](../claims-ledger.md#claim-3) |
| Error routing (H9) | hypothesis passes | One of 2 efficacy hypotheses that pass | [verdict](../../benchmarks/results/capeval/VERDICT.md) |
| Cascade cost target | p50 0.96 times the small model's, limit 3 times | The latency runs were noisy, so the evidence is weak | [claim 51](../claims-ledger.md#claim-51) |
| Proxy overhead, 5 sentences | adds 10 ms at p95 in `filter` mode | Mock generator, GitHub runner | [claim 66](../claims-ledger.md#claim-66) |
| Drift alarm target of the shipped monitor | 91.25% of runs alarm within 100 labels | Simulation. A shift after 200 healthy labels is caught far less often | [claim 62](../claims-ledger.md#claim-62), [claim 65](../claims-ledger.md#claim-65) |

The learned-checker evaluation also found features that the shortlisted rivals do not offer (blind review with planted controls, automatic rollback, per-claim consent). That comparison was made from documentation, not measured ([verdict](../../benchmarks/results/capeval/VERDICT.md)).

## Ties and results that could not decide

| Result | Figure | Source |
| --- | --- | --- |
| Checker after learning from 4,167 simulated trusted labels, against the shipped checker | dev BAcc 67.0 against 67.0: matches, so learning changed nothing measurable | [verdict](../../benchmarks/results/capeval/VERDICT.md), H-G and H-J |
| Adapter trained on whole documents (Stage 7b, H2) | -1.06 BAcc points against an untrained head, p 0.720: a tie against a weak rival, with low power | [learnsim](../../benchmarks/results/learnsim/README.md) |
| Verdict memory against GPTCache | error on repeats 0.298 against 0.196, interval includes zero: inconclusive, with the point estimate against Lumen | [verdict](../../benchmarks/results/capeval/VERDICT.md), H-E |
| Re-ranker against LightGBM on clicks | recall at 4 0.941 against 0.932, interval includes zero: inconclusive | [verdict](../../benchmarks/results/capeval/VERDICT.md), H-F |
| Calibration cut, drift alarm and recipe search in the capability evaluation | no signal: the data gave the two arms nothing to differ on | [verdict](../../benchmarks/results/capeval/VERDICT.md), H-C, H-D, H-I |
| Typed guards on the RAGTruth release risk | the same 63 errors with and without the number-prefix guard | [claim 103](../claims-ledger.md#claim-103) |

## Losses and missed targets

| Result | Figure | Source |
| --- | --- | --- |
| Accuracy on LLM-AggreFact, average balanced accuracy over 11 subsets | Lumen 65.4, HHEM 71.9, MiniCheck-RoBERTa-L 73.2, MiniCheck-Flan-T5-L 74.4. Lumen is lowest on every subset; against HHEM the interval includes zero on three | [claim 81](../claims-ledger.md#claim-81) |
| Supported claims kept | 13.3% to 78.3% by subset | [claim 83](../claims-ledger.md#claim-83) |
| Release risk of the shipped default | 0.0492 is under the 5% cap; the upper 95% bound, 0.0643, is above it. A fitted figure | [claim 104](../claims-ledger.md#claim-104) |
| Certified release on held-out data (T9) | missed: upper bound 0.0914 against 0.05 | [claim 58](../claims-ledger.md#claim-58) |
| Exact-context mode (T10) | missed: 14 of 115 released quotes were context errors | [claim 31](../claims-ledger.md#claim-31) |
| Swap guards (T1) | missed | [claim 35](../claims-ledger.md#claim-35) |
| New drift monitor against CUSUM, delay | 23 wins, 10 ties, 31 losses: does not pass | [drift 6b](../../benchmarks/results/drift-6b/README.md) |
| Injected-instruction detector (Stage 1b) | missed 4 of 9 bars and was taken out of use. It found 82.7% of one attack set but 33.3% of the other, against a bar of 70% | [injection 1b](../../benchmarks/results/injection-1b/README.md) |
| Rewrite guard | refuses correct rewrites that hold a capitalised name; only 1 of 60 good rewrites passed | [injection 1b](../../benchmarks/results/injection-1b/README.md) |
| Label model against Crowd-Kit MACE | error 0.062 against 0.025: trails | [verdict](../../benchmarks/results/capeval/VERDICT.md), H-B |
| Redaction recall of the build that was evaluated, against Presidio | 0.311 against 0.804: trails | [verdict](../../benchmarks/results/capeval/VERDICT.md), H-H |
| Adapter safety (Stage 7b, H5) | risk above the 5% cap in 55 of 55 collection-seeds: loss | [learnsim](../../benchmarks/results/learnsim/README.md) |
| Poisoning defences | one conformance check fails (C15) and H5 fails: partly built | [verdict](../../benchmarks/results/capeval/VERDICT.md) |
| Recipe search | saved 0 labels (H8 fail); gate on the adapter score passed 0 of 11 subsets | [recipe](../../benchmarks/results/recipe/README.md) |
| Stronger checker training: teacher error audit | the largest error family holds 19 of 100 sampled errors, the rule needed 40, so no second data round | [C2 audit](../../benchmarks/results/btm-c2-audit.md) |
| Stronger checker training: three-way head pilot | macro AUROC 0.7321 against a gate of 0.7441: stopped with no candidate | [C2b pilot](../../benchmarks/results/btm-b2-runs.md) |

## Redaction tagger: measured in part

Validation documents only, with a prototype of the engine; no tagger is selected. `ettin-68m` with rules finds 0.978 of primary values (rules only 0.924, `openmed-small` 0.981) but fewer names (0.838 against 0.965) and fewer non-English values (0.675 against 0.893). Its time is not yet measured on the named laptop. Source: [tagger builds](../../benchmarks/results/pii/tagger/README.md).

## End to end

One run on a GitHub runner with 4 vCPUs, with repair on and share previews redacted. The generator was a mock, so no real model's time is included. Source: [end-to-end run](../../benchmarks/results/e2e/README.md).

| Item | Result |
| --- | --- |
| Failure cases: generator down, model missing, disk full, client gone | all handled; the last one needed a fix, which is merged |
| Latency of a request, one at a time | median 884 ms, of which checking takes 860 ms |
| Throughput | does not grow with load: 1.07 requests per second at 1 concurrent, 1.18 at 16, where the median wait is 13.7 s |
| Peak server memory | 598 MB at 16 concurrent |
| Repair | ran on all 40 answers and discarded every attempt: safe, with no benefit shown |

## Not measured

| Item | State |
| --- | --- |
| Corpus certificate | preregistered and the library part is merged; no run on real data ([preregistration](../prereg/2026-12-22-corpus-certificate.md)) |
| Stage 4 repair (rewrite and quote) | no scored run; no result folder |
| Stage 5b remote judge | no scored run |
| Display probability | code merged and off; no scored run |
| Tagger timing on a quiet laptop | not run ([preregistration](../prereg/2026-12-22-ettin-68m-timing.md)) |
| Scored redaction run on the hidden set | not run |

## What this report does not support

- That Lumen is more accurate than HHEM or MiniCheck.
- That learning from a deployment's labels makes the checker better.
- That the true release risk is under 5%.
- That any constructed-stream or simulated result holds on real traffic.
