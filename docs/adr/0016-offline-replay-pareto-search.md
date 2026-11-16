# 0016. Pipeline configurations are searched offline by replaying recorded candidate lists

Status: accepted (built 2026-11-16)

## Context

Retrieval settings (fusion method and weights, candidate depth, rerank depth and blend, token budget, diversity) interact, and each eval run through the server takes minutes. Trying them one at a time by hand covers a handful of points, invites tuning on the numbers that are later reported, and says nothing about the trade-off between quality, context size and latency.

## Decision

1. **Record once, replay many times.** `lumen-lab optimize-dump` asks the server once per case for a wide candidate list (dense and keyword 100 each, cross-encoder scores for the top 60) with every per-retriever score and stage timing, and stores it as JSONL.
2. **Replay in Python.** Fusion (RRF with a keyword weight, or convex over min-max scores), depth cut-offs, rerank blending, MMR diversity and token-budget packing are re-implemented over the recorded lists, so a configuration costs milliseconds instead of a server run. Latency is modelled from the dump's medians: engine base time plus a per-pair rerank cost.
3. **Search on dev only.** An NSGA-style loop (random start, then mutations of the current non-dominated set) maximises recall at budget and minimises context tokens and modelled latency on the frozen dev split. The knee is the front point with the lowest normalised latency plus tokens among those at least as good as the default on recall.
4. **Report on held-out.** The default and the knee are scored on held-out rows with paired bootstrap deltas, and the front, thinned to a few points, is uploaded per eval set as an experiment so the Lab's Pareto tab shows it with intervals. A configuration is adopted only when its held-out delta excludes zero in its favour.

## Alternatives

- **Grid search through the server.** Exact, but hours per sweep on this laptop and limited to a few dimensions.
- **Bayesian optimisation.** Fewer evaluations, but evaluations are already cheap here, and a Pareto set is more useful to a reader than a single optimum.
- **Tuning on all cases.** Faster to a headline number, and the number would not hold.

## Consequences

- The replay is only as faithful as the re-implementation; a test checks that the default configuration reproduces the server's ordering on recorded lists.
- Changes that alter the candidate lists themselves (a new retriever, chunking, query rewriting) need a new dump; changes after retrieval (generation, verification, abstention) are out of its reach.
- The latency model ignores contention; a dump recorded while another heavy job runs inflates the rerank cost.

## As built

First search (M7): 813 configurations, 158 on the front. The default pipeline sits on the front; the knee (convex fusion, α 0.5) gains 0.01 recall on dev and nothing measurable on held-out (all three deltas include zero), so the default is unchanged. No reranked configuration beats the best unreranked one on recall. Results in `benchmarks/results/m7-optimize.md` and `docs/devlog/M7.md`.
