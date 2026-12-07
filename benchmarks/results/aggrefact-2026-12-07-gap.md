# LLM-AggreFact gap analysis for the verifier upgrade (Session 6b)

Figures from `benchmarks/results/aggrefact-2026-12-07.md` and `.json` unless a code file is named. Causes below are hypotheses until an ablation tests them.

## Where it fails

- Lowest absolute: ExpertQA 53.5, AggreFact-XSum 54.2, AggreFact-CNN 54.9, Wice 57.5. Largest gaps to the best checker: XSum 20.1, Wice 19.3, CNN 15.1, MeetB 14.3.
- Closest: Reveal 82.2 and Lfqa 74.2, which are also every checker's best subsets.

## Error pattern

- False rejections dominate. Supported claims kept: XSum 9.1%, ExpertQA 12.8%, CNN 16.8%, Wice 17.1%. Unsupported claims caught: 88.0% to 99.3%.
- Ranking is also weaker, so a threshold alone will not close the gap. Mean AUROC over the eight subsets where no checker failed: Lumen 0.747, HHEM 0.820, MiniCheck-RoBERTa 0.832, MiniCheck-Flan-T5 0.837.
- AggreFact-CNN AUROC is 0.524, close to chance. 276 of its 558 claims have more than one sentence, and one weak sentence fails the claim.
- Accuracy is flat across document length (62.5 to 63.9), so long documents are not the only problem.

## Latency

- p50 0.22 s, p95 1.32 s, mean 0.35 s; by document length the p50 stays between 0.10 and 0.33 s because the number of premises is fixed (`crates/lumen-verify/src/claims.rs`: `PREMISES = 3`, `WINDOWS = 2`, `WINDOW_CHARS = 600`).
- The per-stage split (premise selection, NLI, guard) was not measured by this harness. `benchmarks/results/verify-speed.md` covers M54, which 0.1.2 predates.
- Headroom: HHEM's p50 is 3.3 times Lumen's, MiniCheck-RoBERTa's 11 times.

## Candidate fixes, in order

1. Read more of the document: score all of it in overlapping chunks of up to the model's 512 tokens and take the best chunk per sentence. Costs time in proportion to document length; batch chunks only with fp32, since INT8 scores change with padding (M54).
2. Choose premises with the embedder or reranker rather than word overlap: cheaper than item 1, aimed at paraphrase and summary subsets.
3. Try a checkpoint trained for grounding on long premises (MiniCheck-RoBERTa-L is MIT, 2.6 GB peak here) or distil one; weigh against the 6 GB machine.
4. Revisit the decision rule: the guard, the `uncertain` margin and the all-sentences rule each turn doubt into rejection. Measure each separately.
5. Model reuse and batching: the harness called `lumen_verify.check` once per claim; measure how much of each call is model loading or process overhead before optimising it.

Fit anything on data other than this test split (the benchmark has a dev split, and the repository's own fit split). Then rerun the `aggrefact` workflow with the same seed for a paired comparison.
