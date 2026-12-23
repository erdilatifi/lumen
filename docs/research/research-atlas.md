# Lumen Research Atlas

Started 2026-11-16. Each finding is checked against its primary source (paper, official docs or repository) before it is written here. Every entry says what was verified, what it means for Lumen, and the experiment that would prove it on Lumen's own gold spans.

Labels:

- **Verified**: read in the primary source.
- **Reported**: the authors' own numbers on their own benchmark. Not a promise for Lumen data.
- **Lumen hypothesis**: an idea to test, not a result.

## Where Lumen stands today (from the code, 2026-11-16)

| Area | Current implementation |
| --- | --- |
| Embedder | `bge-small-en-v1.5` (384-d), `bge-base-en-v1.5` in one pipeline, ONNX via `ort 2.0.0-rc.15` |
| Lexical | Tantivy BM25 |
| Fusion | Reciprocal Rank Fusion, `rrf_k: 10`, dense_k 40, keyword_k 40, fused_k 20 |
| Reranker | `ms-marco-MiniLM-L-6-v2`, off by default |
| Vector store | flat file, int8 quantized rows with exact rescoring; Qdrant optional |
| Packing | greedy by rank with overlap-aware token cost, 2000-token budget |
| Verifier | `nli-deberta-v3-xsmall` / `small` NLI per sentence |
| Relevance gate | cross-encoder scores (question, claim), `relevance_min: 0.05` |
| Abstention | weighted confidence from signals, threshold chosen for a target risk |
| Re-anchoring | exact match, then prefix/suffix context fuzzy match, else stale |
| Chunker | recursive 256 tokens, 32 overlap, `context: true` |

M8 open problems that this atlas targets directly:

1. The relevance gate cannot tell "on topic" from "answers the specific detail asked" (rerank scores 0.6 to 0.99 on near misses).
2. Abstention at 5% risk (wrong answers over all questions, refused ones included) keeps only 15 to 28% coverage.
3. p95 latency is dominated by NLI verification of reworded sentences.
4. Synthetic unanswerable labels are noisy (4 of 19 checked were answerable).
5. The held-out split has been read twice and needs replacing.

---

# 1. Retrieval and chunking

## 1.1 Contextual Retrieval (Anthropic, Sept 2024)

Source: https://www.anthropic.com/news/contextual-retrieval (Verified)

- Metric is 1 − recall@20 ("relevant documents that fail to be retrieved within the top 20 chunks").
- Baseline 5.7% failure. Contextual embeddings 3.7% (−35%). Plus contextual BM25 2.9% (−49%). Plus reranking 1.9% (−67%). **Reported.**
- The context is 50 to 100 tokens per chunk, written by an LLM from the whole document, prepended before both embedding and BM25 indexing.
- Rerank setup: retrieve top 150, rerank, keep top 20. Of k = 5, 10, 20, top 20 worked best.
- Negative results worth knowing: generic document summaries prepended to chunks gave "very limited gains"; HyDE and summary indexing "performed poorly" in their evaluation.
- Knowledge bases under about 200k tokens can skip retrieval entirely and go in the prompt.

**Lumen relevance.** Lumen already has `context: true` in the chunker, so the open question is *what* context is added. Lumen runs with no LLM by default, so the LLM-written context is an optional mode. The cheap, offline approximation is structural context: document title + heading path + table caption + code symbol path.

**Lumen experiment.** Four arms on the same gold spans: none / heading-path prefix / heading path + first sentence of section / LLM-written 50-100 token context (where a provider is allowed). Index the prefix in both BM25 and dense. Measure recall@budget and the per-channel "new gold chars" (section 1.6). The gold-span design lets this run with no relabelling, which most teams cannot do.

## 1.2 Late chunking (Jina AI, arXiv 2409.04701)

Source: https://arxiv.org/html/2409.04701v3 (Verified)

- Embed the whole document token by token with a long-context model, then mean-pool each chunk's token span. No training needed; requires a mean-pooling, long-context model.
- Average nDCG@10 across 3 models × 4 BEIR sets: fixed 256 tokens 52.2 → 54.0; sentence 52.4 → 54.3; semantic 52.4 → 53.8. **Reported.**
- Biggest wins at small chunks (NFCorpus with jina-v2-small: 23.5 → 30.0). One slight loss (SciFact, nomic, 70.7 → 70.6). Useless on needle/passkey tasks where surrounding context is irrelevant. Some reading-comprehension sets prefer naive large chunks.
- Overlap between chunks "generally neither improves nor harms" with late chunking (Appendix A.2).
- "Long late chunking" (windows over documents longer than the model limit) beat truncation.

**Lumen relevance.** `bge-small-en-v1.5` uses CLS pooling and a 512-token limit, so late chunking cannot be applied to the current embedder as is. It needs a mean-pooling long-context model (for example nomic-embed-text, jina-embeddings-v2-small; licences must be checked before adoption).

**Lumen hypothesis.** Lumen's 32-token overlap may be pure cost. Run overlap 0 vs 32 on the current pipeline; if recall@budget does not move, drop it and recover about 12% of index size and packing budget.

## 1.3 BGE-M3: dense, sparse and multi-vector from one forward pass (arXiv 2402.03216)

Source: https://arxiv.org/abs/2402.03216 (Verified abstract)

- One model gives dense ([CLS]), learned sparse (per-token weights) and ColBERT-style multi-vector outputs; 100+ languages; inputs up to 8,192 tokens; trained with self-knowledge distillation across the three heads.
- Practical caveat: most libraries do not expose the sparse head; FlagEmbedding is the reference.

**Lumen relevance.** The three heads share one encoder pass, so Lumen could get three retrieval channels for the cost of one inference. The model is XLM-R large (about 568M parameters), heavy for a 6 GB laptop; it is a "stack profile" candidate, not lite.

## 1.4 Reciprocal Rank Fusion: the original paper (Cormack, Clarke, Büttcher, SIGIR 2009)

Source: http://cormack.uwaterloo.ca/cormacksigir09-rrf.pdf (Verified, full paper read)

- Formula: RRFscore(d) = Σ_r 1 / (k + r(d)). "k = 60 was fixed during a pilot investigation and not altered."
- Table 1 (30 systems, TREC 351-400), MAP by k: 0 → .2072, **10 → .2123**, 20 → .2134, 40 → .2138, **60 → .2145**, 80 → .2147, 100 → .2142, 500 → .2098. "Near-optimal, but the choice was not critical."
- RRF beat Condorcet, CombMNZ and the best single system by 4 to 5% on average.
- Their explanation: RRF "harnesses diversity"; one or two systems that rank a document highly can lift it.

**Lumen relevance.** Lumen runs `rrf_k: 10`, tuned on its own data. The paper shows the curve is flat between 10 and 100, so further k tuning is low value. The real levers in fusion are which channels go in (section 1.6) and weighting per channel. Weighted RRF (a per-channel weight w_r multiplying 1/(k + r)) is a free extension worth one experiment, chosen per query type by AutoLab (section 6).

## 1.5 BEIR (Thakur et al., NeurIPS 2021 Datasets, arXiv 2104.08663)

Source: https://arxiv.org/abs/2104.08663 (Verified abstract)

- 18 datasets, 10 systems. BM25 is "a robust baseline". Reranking and late-interaction models are best on average zero-shot, "at high computational cost". Dense and sparse retrievers are cheaper but generalize worse out of domain.

**Lumen relevance.** Confirms Lumen's hybrid design: never drop BM25. For code and identifiers BM25 is often the only channel that finds the exact token.

## 1.6 Small late-interaction model that fits the lite profile: answerai-colbert-small-v1

Sources: https://www.answer.ai/posts/2024-08-13-small-but-mighty-colbert.html, https://huggingface.co/answerdotai/answerai-colbert-small-v1 (Verified)

- 33M parameters (same size as `bge-small-en-v1.5`), Apache-2.0, 96-d per token.
- BEIR average 53.79 vs 51.68 for `bge-small-en-v1.5` and 53.25 for `bge-base-en-v1.5` (109M). **Reported.**
- Model card shows use as a reranker through the `rerankers` library. "Hundreds of thousands of documents in milliseconds, on CPU" is the vendor's claim.

**Lumen relevance (high).** This is the cheapest path to a late-interaction channel on a 6 GB laptop. Two uses:

1. **MaxSim reranker over the fused top 40.** Store per-token vectors only for candidates at query time (compute on the fly), or precompute for small corpora. 96-d int8 per token = 96 bytes per token; a 256-token chunk = about 24 KB, so 100k chunks ≈ 2.4 GB, too big for lite. On-the-fly MaxSim over 40 candidates avoids storage entirely.
2. **Token-level evidence location.** MaxSim gives per-query-token best-matching document tokens. That is a free "which exact words matched" signal, which feeds sub-chunk evidence highlighting and the claim-to-span alignment in section 2. Few systems surface this.

**Lumen experiment.** Rerank arm comparison on dev: none / MiniLM-L6 cross-encoder / colbert-small MaxSim / both. Report recall@budget, p50/p95 added latency.

## 1.7 Small rerankers: published numbers

Source: https://jina.ai/news/smaller-faster-cheaper-jina-rerankers-turbo-and-tiny (vendor report)

| Model | Params | BEIR nDCG@10 |
| --- | --- | --- |
| ms-marco-MiniLM-L-6-v2 (Lumen's current) | 23M | 48.64 |
| jina-reranker-v1-tiny-en | 33M | 48.54 |
| mxbai-rerank-xsmall-v1 | 71M | 48.80 |

**Reading.** At this size class the rerankers are within 0.3 nDCG of each other on BEIR. Swapping the small cross-encoder is not where Lumen's next gain is. The gain is in a *different kind* of signal (late interaction, answer-span extraction, sufficiency), sections 1.6 and 2.

## 1.8 Channel-novelty measurement (Lumen-original method)

**Lumen hypothesis, enabled by gold spans.** For each channel c (BM25, dense, sparse, colbert, structural) and each question, compute

- `gold_chars(c)`: gold characters covered by c's top-k,
- `unique_gold_chars(c)`: gold characters covered by c and by no other channel,
- `redundancy(c)`: share of c's retrieved characters already retrieved by another channel.

A channel earns its latency only if `unique_gold_chars` is non-zero on a meaningful share of questions. This is a direct answer to "does adding a channel add evidence or just results", and it is only computable because Lumen's gold is character spans, not chunk IDs. Publish it per corpus as a "channel contribution" chart in the Lab. No other RAG tool can draw that chart without relabelling per chunker.

---

# 2. Verification, answerability, calibration and abstention

This section targets M8 problems 1 and 2. M8 hand-read 15 wrongly answered "unanswerable" dev questions. In every case the answer quoted on-topic text that missed **a typed detail**: a value, an interval, a platform, an endpoint or a hop count.

Lumen's current checks each answer a different question:

- NLI asks whether the source says this.
- The cross-encoder asks whether the text is on topic.

Nothing in Lumen today asks whether the text contains *the thing the question asks for*. The research below gives three independent ways to answer that.

## 2.1 Sufficient Context (Joren et al., Google, ICLR 2025, arXiv 2411.06037)

Source: https://arxiv.org/html/2411.06037 (Verified)

- **Definition.** (Q, C) has sufficient context if some plausible answer A′ to Q can be derived from C. No ground-truth answer is needed.
- **Autorater accuracy** on 115 human-labelled instances (**Reported**):

  | Autorater | Accuracy |
  | --- | --- |
  | Gemini 1.5 Pro, 1-shot | 93.0% (F1 0.935) |
  | FLAMe 24B | 87.8% |
  | TRUE-NLI | 82.6% |
  | "Contains ground truth" | 80.9% |

- **Hallucination on insufficient context.** Frontier models often answer instead of abstaining when the context is insufficient.
- **Selective generation.** A logistic regression on two features (the sufficiency label and the model's self-rated confidence), with abstention below a threshold. It improves accuracy among answered questions by 2 to 10% over confidence alone.

**Lumen relevance (very high).** This paper describes, in published form, the gap M8 found. Lumen's calibrated logistic over `top_score`, `gap` and `coverage` should gain a **sufficiency feature**. NLI is a usable local proxy for sufficiency (TRUE-NLI scored 82.6%). For this use it must be run as (question turned into a hypothesis, evidence), not (claim, evidence).

## 2.2 A question-conditioned extractive reader as an answerability signal

Source: https://huggingface.co/deepset/minilm-uncased-squad2 (Verified model card)

**What the readers are:**

- `deepset/minilm-uncased-squad2`: MiniLM fine-tuned on SQuAD 2.0, which includes unanswerable questions. Dev set EM 76.1, F1 79.5. On unanswerable questions it returns "no answer" correctly 73.9% of the time.
- `deepset/tinyroberta-squad2`: EM 78.7, F1 81.9, no-answer 81.2%.
- Third-party listings give about 33M parameters for the MiniLM reader. That count is not verified at the source.

**Lumen hypothesis (high value, low cost).** Run an extractive SQuAD-2 reader over the top packed passages for each question. It outputs two things that no current Lumen component produces:

1. **A null score.** The model's evidence that *this passage does not contain an answer to this question*. This is exactly the M8 failure mode.
2. **An answer span.** The exact character offsets of the best answer inside the passage, which is a prediction in the same shape as a gold span. Lumen can:
   - compare it with the gold span (span F1 per question);
   - cite at sub-sentence precision;
   - check whether the generated answer contains it.

**Cost.** One more ONNX model of roughly 33M parameters, run on 3 to 5 passages per question.

**Experiment.** Add `reader_null_margin` as a feature to the abstention logistic and measure coverage at 5% risk on dev.

**Before adoption.** Check the licence on each model card.

## 2.3 Typed-slot answer checking (Lumen design, zero model cost)

**M8 caveat (added in the second pass).** M8 already tried a crude version offline on dev and rejected it: "number asked, number given" lost 9 correct answers to catch 3 unanswerables. The design below differs in three ways, and each must be shown to matter on dev before the check ships:

1. **Fine-grained types.** A duration, a version and a count are different slots; "any number" is not a slot.
2. **Checked against the cited span**, not the answer text alone.
3. **Attribute-anchored.** The typed token must sit near the attribute term the question asks about (for example "timeout"), so a version number in the same span does not satisfy a duration slot.

Report its false-abstain count next to M8's 9 before turning it on.

**Lumen hypothesis.** Use rules to classify the answer type each question expects:

- version
- number
- duration or interval
- size
- date
- URL or endpoint
- path
- identifier (CamelCase, snake_case, `::` paths)
- platform or OS
- count ("how many")
- boolean ("does", "can", "is")

Then require every supported answer claim to contain a token of that type that also appears in the cited evidence span. If the question asks for a default timeout and the cited evidence has no duration, the answer is withdrawn with a new reason, `missing_slot`.

Why it is attractive:

- It is cheap regex and tokenizer work.
- It explains itself to the user: "the question asks for a duration; the evidence has none".
- It targets the failure class behind all 15 hand-read M8 failures.

Measure false abstains on answerable dev questions before turning it on.

## 2.4 MiniCheck: small grounded fact-checkers (Tang, Laban, Durrett, EMNLP 2024, arXiv 2404.10774)

Source: https://arxiv.org/abs/2404.10774 (Verified abstract)

- **Model.** Small checkers trained on synthetic data built to need reasoning across several sentences. They reach GPT-4-level accuracy at over 400× lower cost. MiniCheck-FT5 (770M) scores 74.7% balanced accuracy on LLM-AggreFact. **Reported.**
- **Benchmark.** LLM-AggreFact unifies human-labelled grounded factuality datasets.
- **Negative result.** Explicit claim decomposition and decontextualization did not consistently help.

**Lumen relevance:**

- **(a) A human-labelled benchmark.** Use LLM-AggreFact as the benchmark Lumen's verifier currently lacks.
- **(b) A possible verifier swap.** Benchmark the smallest MiniCheck variant against `nli-deberta-v3-xsmall` on LLM-AggreFact before considering it.
- **(c) No LLM claim splitter.** The negative decomposition result argues against adding one; per-sentence checking is defensible.

## 2.5 FActScore (Min et al., EMNLP 2023, arXiv 2305.14251)

Source: https://arxiv.org/abs/2305.14251 (Verified abstract)

- **Method.** Split the output into atomic facts and score the share that a knowledge source supports.
- **Results (Reported).** ChatGPT biographies scored 58%. The automated estimator's error was under 2% against human labels.

**Lumen relevance.** Fits the Lab's answer evaluation. Decomposition is not needed at serve time (see 2.4).

## 2.6 RAGChecker (Ru et al., NeurIPS 2024 Datasets and Benchmarks, arXiv 2408.08067)

Source: https://arxiv.org/abs/2408.08067 (Verified abstract)

- **Method.** Checks entailment at the claim level, giving separate diagnostics for retrieval and for generation.
- **Results.** Correlates better with human judgement than earlier metrics. Evaluates 8 RAG systems.

**Lumen relevance.** Gold spans make the retrieval-side diagnostics exact rather than estimated by entailment. Adopt the generator diagnostics in the Lab report:

- Did the answer use the gold evidence that was retrieved?
- Was it misled by retrieved text that is not gold?

## 2.7 Calibration (Guo et al., ICML 2017, arXiv 1706.04599)

Source: https://arxiv.org/abs/1706.04599 (Verified abstract)

- Modern neural networks are poorly calibrated.
- Temperature scaling (one scalar) is often the most effective fix, and it does not change accuracy.
- ECE (expected calibration error) bins predictions and compares confidence with accuracy in each bin.

**Lumen relevance.** Lumen's 3-feature logistic already works as a Platt-style calibrator. Two things are missing:

- **Features.** Add the signals from 2.1 to 2.3.
- **Per-stratum calibration.** Fit separately for each question type: numeric, identifier, prose and multi-hop. Report ECE and a reliability diagram per stratum in the Lab.

## 2.8 Risk control with statistical guarantees

Sources (Verified abstracts):

- **Selective classification with guaranteed risk** (Geifman & El-Yaniv, NeurIPS 2017, arXiv 1705.08500).
  - Picks the rejection threshold so that test risk ≤ r* **with probability ≥ 1 − δ**.
  - Headline result: 2% top-5 ImageNet error guaranteed at 99.9% probability with about 60% coverage.
- **Conformal Risk Control** (Angelopoulos et al., arXiv 2208.02814). Controls the **expected** value of any monotone loss, and the bound is tight to O(1/n).
- **Learn then Test** (Angelopoulos, Bates, Candès, Jordan, Lei, arXiv 2110.01052). Casts risk control as multiple hypothesis testing. Works with losses that are not monotone and with several parameters at once.
- **Conformal factuality** (Mohri & Hashimoto, ICML 2024, arXiv 2402.10978).
  - Splits the output into sub-claims, scores each, and **removes the claims below a calibrated threshold** instead of rejecting the whole answer.
  - Gives 80 to 90% correctness guarantees while keeping most of the original output. **Reported.**

**Lumen relevance (very high):**

1. **Upper-bound threshold choice.** Lumen already computes `risk_upper` on the risk curve. Pick the loosest threshold whose **upper confidence bound** on risk is at most the target, then state the guarantee in plain words: "with 95% confidence, the unsupported-answer rate is at most 5% on questions like the calibration set". This is the statistically honest form of the current "target 5%" setting.
2. **Back off instead of abstaining.** Today an answer is all-or-nothing. Lumen already has per-sentence NLI scores, so it can drop the low-scoring sentences, keep the supported ones and mark the answer "partial". This is the most direct lever on the 15 to 28% coverage problem, because many withdrawn answers contain some correct, supported sentences.
3. **Tune thresholds jointly.** Use Learn then Test to tune the NLI threshold, `relevance_min` and `retrieval_floor` together under one family-wise guarantee, instead of tuning each by eye on dev.

Every guarantee assumes the calibration and test questions are exchangeable. Say so in the UI, and detect violations with drift monitoring (section 6).

---

# 3. Evaluation statistics and datasets

This section targets M8 problems 4 and 5, and every "is B better than A" claim in the Lab.

## 3.1 Which paired test to use (Smucker, Allan, Carterette, CIKM 2007)

Source: https://ciir-publications.cs.umass.edu/pub/web/getpdf.php?id=744 (Verified abstract)

- Five paired tests compared on TREC runs: Student's t, Wilcoxon signed rank, sign, shifted bootstrap and randomization.
- Results:
  - Student's t, bootstrap and randomization **largely agree**.
  - Wilcoxon and sign tests detect real differences poorly and can produce false detections. The authors recommend discontinuing them for comparing means.
- A 2009 follow-up found that agreement drops as the number of topics falls.

**Lumen rule.**

- Compare pipeline A vs B per question with a **paired randomization (permutation) test** on the per-question metric. It is exact under the null, needs no distribution assumption, and costs nothing at Lumen's dev sizes.
- Report a **paired bootstrap 95% CI on the difference** next to every p-value.
- Never use Wilcoxon or the sign test.

## 3.2 Many comparisons: Benjamini–Hochberg (JRSS-B 1995)

Source: Benjamini & Hochberg 1995, DOI 10.1111/j.2517-6161.1995.tb02031.x (Verified via abstract and standard references)

- Controls the false discovery rate: the expected share of false "wins" among declared wins. It has much more power than Bonferroni.
- Step-up procedure:
  1. Sort the m p-values.
  2. Find the largest k with p(k) ≤ (k/m)·q.
  3. Reject hypotheses 1..k.
- Proven for independent tests. Benjamini–Yekutieli (2001) covers arbitrary dependence with a log m penalty.

**Lumen rule.** AutoLab tries many configurations against one baseline on the same questions, so the tests are positively dependent and BH applies (the 2001 paper proves BH for positive dependence). Every AutoLab leaderboard should mark winners at FDR q = 0.10 and show the rest as "not distinguishable". Without this, a sweep of 50 configurations shows about 2 or 3 false winners at p < 0.05 by chance.

## 3.3 Prediction-powered inference and ARES

Sources:

- PPI: Angelopoulos, Bates, Fannjiang, Jordan, Zrnic, *Science* 2023, arXiv 2301.09633 (Verified abstract)
- ARES: Saad-Falcon, Khattab, Potts, Zaharia, NAACL 2024, arXiv 2311.09476 (Verified abstract)

**PPI.**

- Combines a small human-labelled set with a large set of model predictions.
- Gives confidence intervals that are valid whatever the predictor is.
- More accurate predictions give narrower intervals.
- The estimator is the mean of predictions on the large set, plus a "rectifier": the mean of (human − prediction) on the labelled set.

**ARES.**

- Fine-tunes small judges on synthetic data and uses PPI with a human validation set of about 150 labels to put CIs on context relevance, faithfulness and answer relevance.
- The abstract claims 78% fewer annotations than annotation-only baselines. **Reported.**

**Lumen relevance (high).** Lumen's correctness judge (M8) and NLI verifier are both "predictors". Today their outputs are reported as if they were truth. Two changes:

1. **Hand-label a small random sample.** About 150 to 200 dev questions, labelled for correct/supported/answerable. Report every judge-based number as a **PPI estimate with a CI**, not a raw judge average. This fixes M8 problem 4 statistically, not just by relabelling.
2. **Rectifier as a health metric.** The size of the rectifier term is a direct measure of judge bias. Track it per release.

## 3.4 How many questions are enough (topic set size design)

Source: Sakai, "Topic set size design", *Information Retrieval Journal* 19, 2016, DOI 10.1007/s10791-015-9273-z (Verified via abstract and citing papers)

- Uses paired t-test or ANOVA power analysis from a variance estimate to decide the number of topics needed for a target power. The convention is α = 0.05, β = 0.20 (80% power).
- Citing work summarises the outcome as a few hundred topics for typical IR effect sizes. That exact figure is **Reported second-hand**.

**Lumen rule.** Before freezing the replacement held-out split (M8 problem 5), compute the needed n from the dev variance of the per-question difference:

n ≈ ((z₁₋α/₂ + z₁₋β) · σ_d / δ)²

Here δ is the smallest effect worth detecting. With σ_d ≈ 0.3 for a binary metric difference and δ = 0.05, n ≈ 280. Print the minimum detectable effect next to every held-out result so that "no significant change" is never misread as "no change".

## 3.5 Grouped splits and leakage (Lumen-original rule set)

**Lumen hypothesis.** Questions generated from the same document share vocabulary and evidence. Random splits put siblings in both dev and held-out and inflate held-out scores.

- **Split by document group,** not by question (scikit-learn `GroupKFold` / `GroupShuffleSplit` semantics).
- **Freeze the held-out split by content hash.**
- **Log every read of the held-out split.** The Lab refuses a third read without a new split. That turns the M8 "held-out has been read twice" note into an enforced rule.

## 3.6 RAGTruth (Niu et al., ACL 2024, arXiv 2401.00396)

Source: https://aclanthology.org/2024.acl-long.585 (Verified abstract)

- Nearly 18,000 RAG responses from several LLMs, annotated by hand at case level and **word level** for hallucination type and intensity.
- Fine-tuning a small model on RAGTruth gives hallucination detection competitive with prompt-based GPT-4. **Reported.**
- Code: https://github.com/particlemedia/ragtruth

**Lumen relevance.** Word-level hallucination spans are the same shape of truth as Lumen's gold spans. Use RAGTruth as the second human-labelled benchmark for the verifier (with LLM-AggreFact, section 2.4), scored at span level. Licence must be checked before shipping any derived model.

## 3.7 Label quality

**Lumen rule.** M8 found 4 of 19 synthetic "unanswerable" labels were answerable. That is about 21%, with a wide CI (Wilson 95%: roughly 8% to 43%).

- Treat label-error rate as a reported quantity with a CI.
- Double-annotate a 50-question subset and report Cohen's κ.
- Any metric difference smaller than the label-error band is not a finding.

---

# 4. CPU performance, ONNX and vector indexing

This section targets M8 problem 3 (p95 dominated by NLI) and the 5.8 GB RAM budget.

## 4.1 What Lumen does today (from `crates/lumen-models/src/onnx.rs`, verified in code)

- Each `Encoder` (embedder, reranker, NLI) builds its **own** ONNX Runtime session with `with_intra_threads(threads())` and `with_inter_threads(1)`.
- `threads()` defaults to `available_parallelism / 2`, clamped to 1..=16.
- Each session sits behind a `Mutex`.
- The model file is `model.onnx`, the full-precision export.

## 4.2 Threading and oversubscription (ONNX Runtime docs)

Source: https://onnxruntime.ai/docs/performance/tune-performance/threading.html (Verified)

- Intra-op threads **spin by default**: faster inference, but the threads use CPU while waiting. The docs advise against spinning when CPU is already busy.
- Setting intra-op threads above the core count causes oversubscription.
- For many concurrent requests the guidance is a low per-session thread count, with concurrency handled at the application level.
- ORT can share one **global thread pool** across sessions. The C API is `DisablePerSessionThreads` + global threading options; the Rust `ort` crate exposes global thread pool options.

**Lumen hypothesis (latency, near-zero cost).** With three sessions each sized to half the cores, a query whose rerank and NLI calls overlap, or two concurrent queries, can run 1.5× more spinning threads than there are cores. That shows up as p95 spikes, not p50. Two arms on the `serve` path with 1, 2 and 4 concurrent clients, comparing p50/p95/p99:

- **(a)** one global ORT pool shared by all sessions, spinning disabled;
- **(b)** the current per-session pools.

M8's p95 problem may be partly scheduling, not model cost.

## 4.3 INT8 dynamic quantization of the ONNX models

Source: https://onnxruntime.ai/docs/performance/model-optimizations/quantization.html (Verified)

- ORT recommends **dynamic** quantization for transformer models, and static quantization for CNNs.
- The CPU path supports U8U8, U8S8 and S8S8 formats.
- ORT publishes no general speed or accuracy numbers. Community reports of 2 to 3× on CPU are **anecdotal**.

**Lumen hypothesis.** The Xenova model repositories Lumen already pulls from (for example `Xenova/nli-deberta-v3-xsmall`) generally ship `onnx/model_quantized.onnx` alongside the fp32 file. Confirm per repo before relying on it. That makes this a **registry-only change**: no conversion step, no new dependency.

Gate it on Lumen's own numbers:

| Model | Gate |
| --- | --- |
| Embedder | recall@budget within the bootstrap CI of fp32 |
| NLI | supported/unsupported agreement with fp32 ≥ 98% on dev claims; held-out risk unchanged within CI |
| Reranker | gold-chars@budget within CI |

Expected gain is the largest on NLI, which is exactly the p95 bottleneck. DeBERTa-v3 has a known sensitivity to quantization of its embedding layer. If agreement drops, quantize only the MatMul nodes, using ORT's op-type selection.

## 4.4 SIMD in Rust

Status (verified across several sources, 2026):

- `std::simd` (portable SIMD) is **still nightly-only**, tracking issue rust-lang/rust#86656.
- `std::arch` intrinsics are stable. Runtime dispatch uses `is_x86_feature_detected!("avx2")` plus a `#[target_feature(enable = "avx2")]` function.

**Lumen relevance.** Lumen's vector file holds int8 codes with a per-row scale (`crates/lumen-store/src/vector.rs`). The int8 dot product is the inner loop of every flat scan.

- **Experiment.** Check whether LLVM already auto-vectorises the scalar loop in release builds by inspecting the assembly for `vpmaddubsw`/`vpdpbusd`/`vpmaddwd`. Only if it does not, add one AVX2 kernel behind runtime detection, with the scalar loop as fallback and as the property-test oracle.
- **Benchmark harness.** Criterion, with 1k, 10k and 100k rows.
- **Expectation.** At Lumen's lite-profile sizes (≤100k chunks × 384-d), a flat int8 scan is on the order of 38 MB of reads per query. That is memory-bandwidth bound at a few milliseconds, so this is worth doing only if Criterion shows the scan above ~5 ms.

## 4.5 Graph indexes: HNSW and DiskANN

Sources:

- HNSW: Malkov & Yashunin, arXiv 1603.09320, IEEE TPAMI 2020 (Verified abstract). Multi-layer proximity graph with random levels; logarithmic search scaling.
- DiskANN: Subramanya et al., NeurIPS 2019 (Verified abstract and poster).
  - A billion points on one machine with 64 GB RAM and an SSD.
  - 95%+ 1-recall@1 under 3 ms mean latency on SIFT1B (16 cores).
  - 5 to 10× more points per node than HNSW/NSG at high recall.
  - The Vamana graph has a smaller diameter, which means fewer sequential disk reads.

**Lumen relevance.** At lite sizes, exact flat scan + exact rescoring is the right default: no recall loss and no build cost. Graph indexes pay off from roughly 10⁶ vectors. The DiskANN layout is the one that fits a 6 GB laptop at large scale: compressed codes in RAM, graph and full vectors on SSD, full vectors read only for reranking. Lumen's "int8 rows + exact rescoring" design is already the in-RAM half of that layout.

## 4.6 Quantization with error bounds: RaBitQ and TurboQuant

Sources (Verified abstracts):

- **RaBitQ** (Gao & Long, SIGMOD 2024, arXiv 2405.12497).
  - D-dimensional vectors become D-bit codes after a random rotation.
  - **Provable error bound** on the distance estimate.
  - Better accuracy/efficiency than PQ.
  - Distances computable with bitwise ops / SIMD.
  - Extended RaBitQ (arXiv 2411.12229) gives multi-bit codes with an asymptotically optimal bound.
- **TurboQuant** (Zandieh, Daliri, Hadian, Mirrokni; arXiv 2504.19874; Google Research blog, March 2026, ICLR 2026).
  - Data-oblivious online quantizer: random rotation, then per-coordinate scalar quantization, plus a 1-bit QJL residual for **unbiased inner products**.
  - Distortion within about 2.7× of the information-theoretic lower bound at every bit width.
  - **TurboQuant exists**; the claim in the research file is confirmed.

**Lumen hypothesis (memory, high value).** Replace the int8 first pass with a **4-bit or 2-bit rotated code + exact rescoring of the top candidates**.

| Code | Bytes per row (384-d) | Reduction vs int8 |
| --- | --- | --- |
| int8 (today) | 384 | — |
| 4-bit | 192 | 2× |
| 1-bit RaBitQ | 48 | 8× |

Two properties make this unusual:

- **No training.** Both methods are data-oblivious: a fixed random rotation and no codebook. That matches Lumen's "no fitting step at ingest" design.
- **A provable bound.** RaBitQ's bound gives a **per-query certificate**. If the k-th rescored candidate beats the bound-adjusted estimate of every unscanned candidate, the top-k is provably exact. Lumen could print "exact top-k: certified" in the trace. No mainstream RAG engine reports that.

**Experiment.** Measure recall@budget and gold-chars against exact fp32 at 1-, 2-, 4- and 8-bit codes, with a rescoring depth of 4×k, plus memory and Criterion scan time.

## 4.7 Qdrant

Qdrant stays the optional "stack" backend. Its docs list scalar, product and binary quantization with rescoring; Lumen should map its own quantization setting onto the Qdrant setting so the two backends are comparable in the Lab. **Not re-verified in this pass**; check the Qdrant docs for the exact option names before implementing.

---

# 5. Ingestion, Unicode and source alignment

## 5.1 What Lumen does today (verified in code)

**PDF.** Parsed with `pdf-extract` 0.12, wrapped in `catch_unwind`. An external OCR command can be set (`LUMEN_OCR_COMMAND`). There is no layout model and no table structure.

**Other formats.**

- HTML: `scraper`.
- Code: tree-sitter (Rust, Python).
- Segmentation: `unicode-segmentation`.

**Re-anchoring** (`crates/lumen-core/src/span.rs`) tries three steps in order:

1. **Exact match.** Find the quoted text, picking the occurrence whose surrounding prefix and suffix match best.
2. **Fuzzy match.** Find an exact 24-character prefix and an exact 24-character suffix no more than `2·len + 64` bytes apart.
3. **Stale.** Used when neither step finds the span.

## 5.2 Lumen's anchors follow the W3C design; the fuzzy step can be much stronger

Sources (Verified):

- W3C Web Annotation selectors:
  - TextQuoteSelector: exact text plus prefix and suffix.
  - TextPositionSelector: start and end offsets.
  - Read via the W3C note at https://www.w3.org/TR/wpub-ann/.
- Hypothesis fuzzy anchoring: https://web.hypothes.is/blog/fuzzy-anchoring/

**How Hypothesis anchors a quote.**

1. Run a fuzzy search for the prefix near the stored position.
2. Compare the text between prefix and suffix with the stored exact text. Accept the match if the difference is below a threshold.
3. If that fails, run a fuzzy search for the exact text itself.

It uses diff-match-patch: the Bitap algorithm for approximate matching and Myers' algorithm for diffs.

**Gap in Lumen.** The fuzzy step needs both the prefix and the suffix to match exactly. Any of these turns a recoverable citation into `Stale`:

- one edited character inside the 24-character context;
- a reflowed line;
- a changed quote mark.

**Lumen hypothesis (supports the "evidence that survives edits" promise).**

**(a) Diff-based remapping on re-ingest.** When a document changes, compute a Myers diff between the old and new text. Myers (1986, *Algorithmica* 1:251–266) runs in O(ND). Map every stored span through the edit script in one pass.

- Spans in unchanged regions move exactly.
- Spans that overlap edits are flagged with the share of their characters that changed.
- The result is deterministic and explainable ("3 of 41 characters changed").
- Cost is one diff per changed document, not one search per span.
- The `similar` crate implements Myers and Patience diff. It is a new dependency, so it must justify itself against roughly 150 lines of own code.

**(b) Approximate fallback.** Only when the old text is unavailable, run a Hypothesis-style approximate search with a bounded edit distance. Report the acceptance threshold as a score.

**(c) Citation survival rate.** Report it per corpus update, split into exact, moved, changed and stale. No RAG product publishes this number.

**Lumen experiment.**

1. Take 50 documents.
2. Apply synthetic edits: a typo fix, a paragraph insert, a reflow, quote normalisation, and a section move.
3. Measure the share of gold spans that re-anchor to the right place under three methods: the current one, (a), and (a)+(b).

## 5.3 Unicode correctness of offsets

Standards (stable references, not re-fetched in this pass):

- UAX #15 defines the normalization forms.
- UAX #29 defines grapheme, word and sentence boundaries.

**Lumen rules.**

**Store spans in one declared unit.** Lumen's `CharMap` converts bytes to chars. JavaScript in `web/` indexes UTF-16 code units, so each character outside the Basic Multilingual Plane shifts every later offset by one. That includes most emoji and some CJK. The API should either name the unit explicitly or return both.

**Never normalise the stored source text.** Normalise only the search key (NFKC plus case-fold for matching), then map hits back to raw offsets.

**Add a property test.**

- Inputs: random Unicode documents with combining marks, ZWJ emoji, CRLF and right-to-left text.
- Path: every span goes through `CharMap`, then the API JSON, then the web highlighter.
- Pass condition: the span lands on the same grapheme boundaries at every step.

## 5.4 PDF and HTML parsers

Sources (Verified abstracts):

**Docling** (IBM, arXiv 2408.09869).

- MIT licence.
- A layout object detector, plus TableFormer for table structure.
- Described as running efficiently on commodity hardware.
- Table-structure TEDS of 93.6, against 73.0 for Camelot. **Reported.**

**OmniDocBench** (Ouyang et al., CVPR 2025, arXiv 2412.07626).

- Benchmarks pipeline tools (MinerU, Marker, Docling) and VLMs across 9 document types.
- Metrics: text edit distance, table TEDS, formula accuracy and reading order.
- Per-tool numbers were not confirmed in this pass. Read them from the paper's tables before quoting.

**Trafilatura** (Barbaresi, ACL 2021 demos).

- Extracts the main text from HTML.
- F1 on the author's 500-page benchmark (**Reported**):

  | Extractor | F1 |
  | --- | --- |
  | Trafilatura | 0.912 |
  | readability-lxml | 0.804 |
  | boilerpipe port | 0.766 |

**Lumen relevance.**

**Current limit.** `pdf-extract` returns a text stream with no reading order, no tables and no headings. That caps chunk quality and the contextual prefixes from section 1.1 on PDFs.

**Docling as an optional converter.** This is the lowest-cost upgrade that keeps the Rust core intact:

- Run Docling as an external converter through the same command hook already used for OCR.
- Ingest its Markdown or JSON output.
- Map its offsets back to the extracted text.

**MinerU and Marker.** Both need GPU-class models for good speed, and their licences need checking. They are stack-profile options only.

**HTML.** Run a Trafilatura-style main-content pass (boilerplate removal) before chunking, so navigation text never becomes "evidence".

## 5.5 Gold spans that survive parser changes

**Lumen-original rule.** Anchor gold spans to the extracted text plus a quote selector, not to raw offsets alone. When the parser changes, gold spans re-anchor through 5.2.

Before adopting any new parser, measure the share of gold spans that go stale and report it as the parser's gold-stability cost. Otherwise a parser upgrade silently invalidates the evaluation set.

---

# 6. Evidence selection, mutation testing and AutoLab

## 6.1 Packing as budgeted submodular selection

Sources:

- Carbonell & Goldstein, MMR, SIGIR 1998 (standard reference).
- Lin & Bilmes, "A Class of Submodular Functions for Document Summarization", ACL 2011, https://aclanthology.org/P11-1052/ (Verified abstract).

**MMR.** Greedily picks the item that maximises λ·relevance − (1−λ)·(max similarity to the items already selected).

**Lin & Bilmes.**

- Frame extractive selection under a length budget as maximising a monotone submodular objective: coverage plus a diversity reward.
- A scalable greedy method then has a constant-factor optimality guarantee.
- The budgeted bound is in the earlier paper, Lin & Bilmes, "Multi-document Summarization via Budgeted Maximization of Submodular Functions", NAACL 2010 (N10-1134), Theorem 1 (Verified in the PDF). Greedy by gain per cost (scale r = 1), followed by a final comparison with the best single item that fits the budget, gives f(G) ≥ (1 − e^(−1/2)) · f(OPT) ≈ 0.393 · f(OPT) for a normalised monotone submodular f. Plain greedy by gain per cost without that final comparison has no constant bound. Empirically the greedy reached over 90% of the ILP optimum on DUC'03 (**Reported**).

**Lumen relevance (high).** `pack.rs` is already a greedy, cost-aware selector: it ranks by order and charges the new tokens each passage adds. What it lacks is an explicit objective. Proposed:

F(S) = Σ over question terms t of min(coverage of t by S, cap) + λ · Σ over clusters of sqrt(relevance mass of S in the cluster)

- **Coverage term.** Rewards covering every question term. This is the M8 "typed detail" problem again.
- **Square-root term.** The Lin & Bilmes diversity reward: each extra passage from the same cluster adds less.

Running greedy by marginal gain per token on F keeps the guarantee. It also replaces the hand-made overlap rule with two knobs the Lab can tune: λ and cap.

**Experiment.**

- Arms: the current pack, MMR with λ ∈ {0.5, 0.7, 0.9}, and submodular F.
- Metrics: gold-chars@budget and unique-gold-chars.
- Budget: fixed at 2000 tokens.

## 6.2 RAPTOR (Sarthi et al., ICLR 2024, arXiv 2401.18059)

Source: https://proceedings.iclr.cc/paper_files/paper/2024/hash/8a2acd174940dbca361a6398a4f9df91-Abstract-Conference.html (Verified abstract)

- Recursively embeds, clusters and summarises chunks into a tree, then retrieves across its levels.
- With GPT-4, it beats the previous best QuALITY result by 20 points of absolute accuracy. **Reported.**

**Lumen relevance (limited).** The summaries are LLM-written, not source text. They cannot be cited, and they break the rule that every sentence links to a source span.

The tree is still useful as a router:

- Retrieve a summary node.
- Expand it to its source chunks.
- Cite only the source spans.

It is a stack-profile option for long-document and multi-hop corpora, and it needs an LLM at ingest.

## 6.3 Evidence Mutation Testing (built on published RAG mutation testing)

**Basis.** Metamorphic testing (T. Y. Chen et al., 1998 technical report and later surveys; standard reference). When no oracle exists, test relations between outputs under input transformations.

**Prior art (corrected in the second pass, see 8.0).** This is not Lumen-original. Two 2026 papers do it for RAG:

- Kim, Pasini, Tonella, "When Knowledge Changes: Metamorphic Testing of RAG Systems with Mutations", ASE 2026, arXiv 2607.26843 (Verified).
- Du, "What Would Fix This RAG Failure?", arXiv 2608.08944, paired evidence interventions (Verified).

Section 8.10 has their numbers. What stays specific to Lumen is the oracle: character-level gold spans, revision history and per-claim verification statuses make the expected behaviour checkable without an LLM judge.

**Lumen hypothesis (the strongest trust feature in this atlas).** For each answered question, apply cheap mutations to the evidence, not the question. Then check that the system reacts the way a faithful system must:

| Mutation of the cited evidence | Required behaviour |
| --- | --- |
| Delete the cited span | Answer withdrawn, or a different span cited |
| Swap a number, date or identifier in the span | NLI flips to unsupported; answer changes or abstains |
| Negate the key verb | NLI flips to contradiction |
| Replace the span with an on-topic distractor from the same document | Abstain (`missing_slot` or unsupported) |
| Paraphrase the span, keeping its meaning | Answer and support unchanged |
| Shuffle the order of the other packed passages | Answer unchanged |

**Mutation score.** The share of mutations the pipeline reacted to correctly.

- It needs no labels, so it runs on any corpus, including the user's own documents.
- It measures directly whether a citation is **causal** (the answer depends on it) or **decorative**.

**Experiment.**

- Implement the first two mutations in the Lab as deterministic text edits, with no LLM.
- Report the mutation score for each pipeline next to its accuracy.
- Treat every surviving mutation as a concrete bug report. An example is an answer that does not change when its evidence is deleted.

## 6.4 AutoLab: search, statistics and multiple objectives

Sources:

- Hyperband: Li, Jamieson, DeSalvo, Rostamizadeh, Talwalkar, JMLR 18(185), 2018, arXiv 1603.06560 (Verified).
- NSGA-II: Deb et al., IEEE TEC 2002 (standard reference).

**Hyperband.**

- Runs several successive-halving brackets, trading the number of configurations against the budget given to each.
- Needs only two abilities: sample a configuration, and evaluate it at a chosen budget.
- The authors report it outperforms Bayesian optimization because it examines more configurations. **Reported.**

**NSGA-II.** Finds a Pareto front over several objectives.

**Lumen design.**

1. **Budget = number of dev questions.** This is Hyperband with questions as the resource. Cost falls roughly with the pruning rate, and no training is needed.
   - Evaluate N configurations on 50 questions.
   - Keep the best third and evaluate them on 150.
   - Keep the best third of those and evaluate on all of dev.
2. **Objectives.**
   - Show a Pareto front, not a single winner, over: accuracy among answered questions, coverage, p95 latency, and RAM.
   - Attach to every point its paired test against the baseline, with BH correction (section 3.2).
3. **Overfitting guard.** Tune on dev. Re-score the final front on held-out exactly once, under the read-count rule in section 3.5.

## 6.5 Control theory: stable thresholds in production (Lumen hypothesis)

Abstention thresholds and the batching window are set points that live under drift. Two standard control ideas apply:

- **Hysteresis.** Do not move a threshold on every recalibration. Change it only when the new upper risk bound differs from the current one by more than a margin. Answers to the same question then stay stable across updates.
- **Drift detection.** Track the running abstention rate and mean confidence per collection on an EWMA chart. Raise "recalibrate" when either leaves its control limits. This is the exchangeability check promised in section 2.8.

---

# 7. Prioritised plan: what moves Lumen furthest

Revised after the second pass (section 8). The ranking weighs three things:

- the size of the effect on the M8 open problems;
- whether it makes Lumen do something no mainstream RAG engine does;
- the cost on a 5.8 GB laptop.

Every item ships with its experiment, and nothing ships on a dev-only win. Phase A is the measurement foundation, so every later claim is statistically defensible.

## Phase A: measurement foundation

| # | Change | Targets | Cost | Section |
| --- | --- | --- | --- | --- |
| 1 | Paired permutation test + bootstrap CI on every A/B; BH at q=0.10 on every sweep; minimum detectable effect printed; Brier and log loss next to ECE | all claims | small, Python only | 3.1–3.4, 8.6 |
| 2 | Three-tier split (dev / confirmation / sealed), grouped by document, hash-frozen, read counts enforced, sized by power analysis | M8 #5 | small | 3.4, 3.5, 8.13 |
| 3 | Hand-label 150–200 dev questions, chosen by disagreement and diversity, 20% double-labelled with κ; judge numbers as PPI estimates | M8 #4 | labelling time | 3.3, 3.7, 8.13 |
| 4 | Reproducibility record on every run; the Lab refuses comparisons that differ in more than the factor under test | all claims | small | 8.8 |
| 5 | Stage traces with `queue_ms`; Criterion per stage; open-loop load test | M8 #3 | small | 8.12 |

## Phase B: answer what was asked

| # | Change | Targets | Cost | Section |
| --- | --- | --- | --- | --- |
| 6 | Question classifier shared by slot checks, routing and per-stratum calibration | M8 #1 | rules | 8.2 |
| 7 | Typed-slot check (`missing_slot`): fine-grained, checked against the cited span, anchored to the attribute; false abstains compared with M8's rejected crude check | M8 #1 | rules | 2.3 |
| 8 | SQuAD-2 reader null margin + answer span as abstention features; sub-sentence citations | M8 #1, #2 | one ~33M ONNX model | 2.2 |
| 9 | Evidence Completeness Planning: slot table, one targeted re-retrieval, partial answers naming the missing slot | M8 #1, #2 | small + one retrieval | 8.3 |
| 10 | Staged verifier with explicit statuses; support and completeness reported separately; verifier error correlation measured | M8 #1 | medium | 8.4 |
| 11 | The five-arm ablation A–E on the fresh split (needs a refusing generator for the full picture) | M8 #1, #2 | one run per arm | 8.5 |
| 12 | Code-symbol graph via tree-sitter; declaration-only lines expand to their body | M8 #1 (rmcp) | medium | 8.9 |

## Phase C: trust that can be stated

| # | Change | Targets | Cost | Section |
| --- | --- | --- | --- | --- |
| 13 | Partial answers: drop low-support sentences instead of withdrawing the whole answer | M8 #2 | small | 2.8 |
| 14 | Risk Contract: upper-bound threshold (SGR/LTT), cost ratio from the user, guarantee printed in plain words, recalibration triggers | M8 #2, trust | small | 2.8, 8.6 |
| 15 | Evidence Mutation Testing with sham controls, Pair-ID repair direction, per-generator mutation score | trust | medium | 6.3, 8.10 |
| 16 | Injection and hidden-text defences outside the model; attack suite reporting attack success with clean accuracy | security | medium | 8.11 |
| 17 | Answer provenance record (PROV-O JSON-LD) | trust | small | 8.8 |
| 18 | Bitemporal validity, `stale` status and `--as-of` historical replay | trust, unique | medium | 8.7 |
| 19 | Diff-based span remapping + citation survival rate; Unicode re-anchor metrics | trust | medium | 5.2, 8.14 |
| 20 | Drift by kind (MMD, KS/JS, EWMA, CUSUM) wired to recalibration | trust | medium | 6.5, 8.13 |

## Phase D: speed, retrieval and ingestion

| # | Change | Targets | Cost | Section |
| --- | --- | --- | --- | --- |
| 21 | Quantized NLI/embedder ONNX judged by decision disagreement; one CPU budget across Tokio, Rayon and ORT; admission control with RFC 7807 503 | M8 #3 | registry + config | 4.2, 4.3, 8.12 |
| 22 | Submodular packing objective with question-term coverage | recall@budget | medium | 6.1 |
| 23 | Channel-novelty chart; inference-free sparse arm; colbert-small MaxSim arm | retrieval | medium | 1.6, 1.8, 8.15 |
| 24 | Parser arbitration with Docling on flagged regions; table rows with headers; Trafilatura-style HTML cleaning | ingestion | external tool | 5.4, 8.14 |
| 25 | Rotated low-bit codes (RaBitQ/TurboQuant style) with a certified exact top-k | RAM, unique | larger | 4.6 |
| 26 | AutoLab: successive halving over questions, factorial checks for interactions, Pareto front with BH-marked winners | tuning | medium | 6.4, 8.13 |
| 27 | Stack profile only: GraphRAG-style global mode routing to source spans; RAPTOR router | global questions | LLM at ingest | 6.2, 8.9 |

## What would make Lumen extraordinary

Five properties together, each computable on the user's own documents because of Lumen's character-level gold spans and revision history:

1. **Every answer says what it covers and what it could not.** Each requested detail is either backed by a cited span or named as missing (items 7–10). Partial answers replace silence (item 13).
2. **Every answer carries a stated contract.** For example: "≤5% unsupported at 95% confidence on this collection, calibrated on set X, recalibrate on drift" (items 14, 20).
3. **Every citation is shown to be causal.** Delete the evidence and the answer changes; add the missing evidence and it heals; a matched benign edit changes nothing (item 15). Edit the document and the citation follows the text (item 19).
4. **Every answer can be replayed.** "What would Lumen have said on 1 March, from the documents valid then, and why?" (items 17, 18).
5. **Every retrieval and speed claim is exact.** Certified top-k under compression (item 25); each channel's unique gold characters (item 23); latency split into compute and queueing (item 5).

Mutation testing for RAG now has published prior art (8.10), and GraphRAG, risk control and temporal retrieval exist separately. What no mainstream engine combines is these five on the user's own data with no labels needed at serve time.

---

# 8. Second pass: additions and corrections

Added on 2026-11-16, after the first atlas was checked against a second research document, "Lumen research: what the evidence actually suggests". Its claims were checked against primary sources or the code where possible. Every M8 number it quotes matches `docs/devlog/M8.md`.

## 8.0 Corrections

| Topic | First pass or second document said | Corrected to |
| --- | --- | --- |
| Evidence Mutation Testing (6.3) | "Lumen-original" | Published RAG prior art in 2026 (Kim et al., ASE 2026; Du, Pair-ID). Lumen's angle is the gold-span oracle. See 8.10. |
| Budgeted submodular bound (6.1) | constant not verified | (1 − e^(−1/2)) ≈ 0.393, with the best-singleton comparison (Lin & Bilmes, NAACL 2010, Theorem 1). Verified. |
| Typed-slot check (2.3) | presented as untested | M8 rejected a crude "number asked, number given" check: 9 correct answers lost for 3 unanswerables caught. 2.3 now lists what must differ. |
| HyDE | the second document proposes it | Anthropic's contextual retrieval write-up reports that HyDE "performed poorly" in its tests (1.1). Dev-only arm, never a default. |
| Prompt-injection defence | "label sources as untrusted" | `configs/prompts/answer.md` already says the sources are data, not instructions. The OWASP cheat sheet says such labels are not an enforcement boundary. See 8.11. |
| OpenTelemetry GenAI | presented as a standard | Every GenAI convention is at **Development** status. Since semconv v1.42.0 (June 2026) they live in a separate `semantic-conventions-genai` repository. Pin a version. |
| MinerU | "stack-profile option" | Licence is uncertain. Secondary sources say it moved from AGPL-3.0 to a custom Apache-based licence in 3.1.0; MinerU2.5 is listed as AGPL. Read the licence in the repository before any use. |
| Atomic claim extraction (second document, verifier stage 2) | proposed as a verifier stage | MiniCheck found decomposition and decontextualization did not consistently help (2.4). Keep per-sentence claims; extract atoms only in the Lab's judge. |

## 8.1 What the first atlas had that the second document lacks

These stay in the plan, so nothing is lost when the second document is used as a guide:

- Sufficient Context and the question-as-hypothesis NLI feature (2.1).
- The SQuAD-2 reader's null score and answer span (2.2).
- Conformal factuality: partial answers instead of all-or-nothing (2.8).
- Learn then Test: joint tuning of the three thresholds (2.8).
- Prediction-powered inference for judge numbers (3.3).
- Smucker's test choice and topic-set sizing (3.1, 3.4).
- ORT spinning and thread-pool sharing (4.2).
- RaBitQ's certified exact top-k (4.6).
- Hypothesis-style diff remapping with a citation survival rate (5.2).
- `colbert-small` as a late-interaction arm (1.6).

## 8.2 Query understanding and routing (Lumen design)

One rule-based question classifier, shared by three consumers:

| Class | Example | Route |
| --- | --- | --- |
| Typed factoid | "What is the default timeout?" | slot check (2.3), reader (2.2) |
| Procedural | "How do I enable TLS?" | ordered spans, completeness of steps |
| Comparison | "X vs Y" | one slot per side, both required |
| Multi-part or multi-hop | "Which version, and when did it change?" | Evidence Completeness Planning (8.3) |
| Global | "What are the main themes?" | global mode (8.9), not chunk retrieval |
| Out of scope | no corpus term overlap | early abstain |

The same class feeds per-stratum calibration (2.7), so the classifier earns its place three times. Measure its accuracy on 100 hand-labelled dev questions before routing on it. A wrong route must fall back to the default path, never to abstention.

## 8.3 Evidence Completeness Planning (Lumen hypothesis, from the second document)

Before retrieval, turn the question into **required slots**: entity, attribute and expected type, for example (service, required version, version) and (requirement, change date, date). After packing, mark each slot as covered when a packed span contains a token of the right type next to the attribute term (the 2.3 rule), or the reader (2.2) returns a span with a positive margin.

For each uncovered slot:

1. Run **one** extra retrieval with a slot-expanded query (entity + attribute + type hint), within a latency budget.
2. Add only new spans that cover the slot.
3. If the slot is still uncovered, the answer is partial, and it names the slot it could not support: "The required version is 3.13 [S1]. No source gives the date this changed."

This differs from the relevance gate. The gate asks "is it on topic"; this asks "is every part of the question covered". It is also the honest form of the M8 "next" note: refusal is the only fix for on-topic misses, and a named missing slot is a refusal the user can act on.

**Experiment.**

- Arms: top-k, MMR, submodular F (6.1) and slot-driven re-retrieval, all at equal token budget.
- Metrics: slot coverage, gold-span recall, unsupported claims, false abstains, tokens and added p95.
- Data: the dev questions with more than one requested detail, labelled by hand. The current sets have few, so write some.

## 8.4 Verification as staged checks with explicit statuses (Lumen design)

The second document proposes six stages: requirement extraction, claim extraction, evidence alignment, support and contradiction, exact consistency, and completeness. Mapped onto Lumen, cheapest first, stopping as soon as a status is decided:

| Stage | Lumen component | Cost | Status it can decide |
| --- | --- | --- | --- |
| Requirements | question classifier and slots (8.2, 8.3) | rules | — |
| Claims | per-sentence split (already shipped) | rules | — |
| Alignment | the cited span, not the chunk; reader span (2.2) | exists, plus one small model | — |
| Exact consistency | typed tokens, numbers, versions, negation, version order | rules | `contradicted`, `missing_slot` |
| Support | exact quote, else NLI | exists | `quoted`, `entailed`, `unsupported`, `contradicted` |
| Relevance | cross-encoder gate (M8) | exists | `off_topic` |
| Temporal | span revision and validity (8.7) | metadata | `stale` |
| Completeness | slot table (8.3), at answer level | rules | `partial`, `complete` |

Two rules from the second document are worth keeping verbatim in spirit:

- **Support and completeness are separate outputs.** Every sentence can be supported while the answer is still incomplete. Report both, and never fold them into one score.
- **Deterministic checks first for values.** NLI is not a check that a cited value is 3.13 rather than 3.12.

**Verifier error correlation (Lumen hypothesis).** The NLI model and the reranker are both small cross-encoders reading the same text, so their errors are likely correlated. Before treating them as independent features in the abstention logistic, measure on the hand-labelled set how often both are wrong on the same claim (a 2×2 error table per pair, with the phi coefficient). Correlated signals add less than their individual accuracy suggests.

## 8.5 The next M8 experiment: a five-arm ablation

Adopted from the second document. Run every arm on the same question set, source revisions and generator:

| Arm | Relevance gate | Claim support | Completeness |
| --- | --- | --- | --- |
| A | off | current verifier | none |
| B | on | current verifier | none |
| C | off | staged verifier (8.4) | none |
| D | off | current verifier | slot coverage (8.3) |
| E | on | staged verifier | slot coverage |

Record, per arm, with paired CIs (3.1):

- unsupported-answer risk;
- wrong-answer rate;
- false abstains;
- completeness;
- citation correctness;
- coverage;
- engine p50/p95;
- judge–human disagreement.

A against B is M8 itself, which makes it a reproducibility check. Two conditions apply before any result is trusted:

- **A fresh split** (8.13). The held-out split has been read twice.
- **A generator that can refuse.** The mock quotes and never refuses, so it understates what completeness checks can do. A hosted model needs the owner's approval (M8 "Next").

## 8.6 Proper scoring rules and the Risk Contract

**Brier score and log loss (standard references: Brier 1950; Murphy's decomposition).** ECE depends on the binning and is not a proper scoring rule. Report Brier score and log loss next to ECE for the abstention model. Murphy's decomposition splits Brier into reliability, resolution and uncertainty. Resolution is the part new features (2.1–2.3) should raise; reliability is what temperature scaling fixes.

**The Risk Contract (from the second document; Lumen design).** Replace the "confidence threshold" slider with a versioned policy object, stored per collection, returned by the API and shown in the UI:

| Field | Example |
| --- | --- |
| Failure controlled | unsupported answer |
| Target risk and confidence | ≤ 5% at 95% |
| Method | upper confidence bound (SGR), or LTT for joint thresholds |
| Calibration set | name, content hash, size n |
| Observed coverage and false-abstain rate | 31%, 6% |
| Assumption | calibration and live questions exchangeable; question classes covered |
| Recalibrate when | drift alarm (8.13), corpus revision share changed by more than x%, or every N days |

**Decision-theoretic threshold (Chow's rule, standard reference).** With a cost c for a wrong answer and a gain g for a right one, answering pays when p(correct) > c / (c + g). The contract can take the cost ratio from the user, "a wrong answer costs 5× an abstain", instead of a raw threshold. That is the Bayesian-decision part of the second document in one line.

A guarantee covers only the loss it defines. A contract on unsupported answers says nothing about incomplete answers or false abstains, and the UI must say so.

## 8.7 Temporal evidence and historical replay

Sources:

- TimeR4, EMNLP 2024 (2024.emnlp-main.394) (Verified).
  - Rewrites implicit time references in the question into explicit ones.
  - Retrieves with a contrastive retriever trained on perturbed timestamps.
  - Reports relative gains of 47.8% and 22.5% on two temporal QA sets (**Reported**).
- Piryani, Abdallah, Mozafari, Anand, Jatowt, temporal IR and QA survey, arXiv 2505.20243 (Verified).

**What Lumen has.** `migrations/sqlite/0002_revisions.sql` keeps every revision of a document with its content hash, and gold spans carry a revision. That is transaction time: when Lumen learned the text. There is no valid time: when the text was true.

**Lumen design.**

1. **Bitemporal metadata.** Add `valid_from`, `valid_until` and `supersedes` to documents. Fill them from front matter, changelog dates or an explicit ingest flag. Leave them null when unknown, and never guess.
2. **Rule-based time normalisation.** Turn "currently", "since 2.0" and "last year" into explicit constraints, the TimeR4 idea without an LLM. Apply them as a filter and a ranking feature.
3. **The `stale` status (8.4).** It applies when a cited span belongs to a superseded or expired document.
4. **Historical replay.** `query --as-of <time>` restricts retrieval to the revisions that existed at that time. Because gold spans carry revisions, an old evaluation can be re-run against the corpus as it was. That separates "the engine got worse" from "the documents changed".

**Experiment.** Build a temporal question set from revision pairs where the answer changed, with the gold span on each side. Compare similarity-only with validity-aware ranking on current-answer and as-of-answer correctness.

## 8.8 Evidence graph and provenance

**W3C PROV-O (W3C Recommendation, 2013; standard reference).** It defines Entity, Activity and Agent, with relations such as wasDerivedFrom and wasGeneratedBy. Map Lumen onto it:

| PROV-O | Lumen |
| --- | --- |
| Entity | document revision, span, claim, answer |
| Activity | ingest, retrieve, pack, verify, generate |
| Agent | model name and hash, pipeline config hash, code commit |

**Answer provenance record (Lumen design).** Each answer gets a PROV JSON-LD record, exportable from the UI. It holds every claim → span → revision → document, the models and config that touched it, and its verification status. That turns "why did it say this" into a lookup, and it is the record historical replay (8.7) needs.

**Reproducibility record.** The second document's list for every experiment fits the same record:

- dataset version;
- source revisions;
- gold-span version;
- model hashes;
- code commit;
- pipeline config;
- hardware and runtime settings;
- seeds;
- confidence intervals;
- annotation provenance.

The Lab report should refuse to print a comparison when the two runs differ in anything except the factor under test.

## 8.9 Knowledge graphs

Sources:

- Edge et al., GraphRAG, arXiv 2404.16130 (Verified).
  - LLM-extracted entity graph and community summaries, answered map-reduce over communities.
  - Better comprehensiveness and diversity on "global" questions over corpora of about 1M tokens (**Reported**).
  - Expensive at ingest.
- Min et al., "Towards Practical GraphRAG", arXiv 2507.03226, CIKM 2025 (Verified).
  - Builds the knowledge graph with **dependency parsing instead of an LLM** and reaches about 94% of the LLM-built graph's performance (61.87 vs 65.83).
  - Retrieves hybrid with RRF.
  - Reports up to 15% and 4.35% gains on two SAP code-migration sets (**Reported**).
- Liu, Xu, McAuley, RepoBench, ICLR 2024 (Verified): repository-level code retrieval (R), completion (C) and pipeline (P) tasks.

**Lumen relevance.**

- **Global mode, not a retriever.** GraphRAG summaries are LLM text and cannot be cited, the same rule as RAPTOR (6.2). Use community summaries only to route a global question to source spans, and cite the spans. It is a stack-profile option.
- **Code-symbol graph (Lumen hypothesis, high value for the rmcp set).** Extract definitions, references, `impl` blocks and call edges with tree-sitter at ingest, with no model. This addresses M8's declaration-only failure directly. A line such as `pub fn validate(&self) -> Result<(), String> {` becomes a node whose body and doc comment are its evidence. A declaration line alone is then never quotable, because the graph expands it to its body. Benchmark retrieval on RepoBench-R and on the rmcp gold spans.
- **Dependency-parse KG for prose.** It is the cheap path to entity–relation edges. It needs a parser model, so it belongs in the Python lab first, as an experiment, before any Rust port.

## 8.10 Evidence Mutation Testing: prior art and a richer taxonomy

Sources:

- Kim, Pasini, Tonella, ASE 2026, arXiv 2607.26843 (Verified).
  - 11 mutation operators at two levels: before chunking (the index) and after (the retrieved context).
  - More than 28,000 mutants over 5 datasets.
  - Metamorphic violation rates of 4.9–10.2%.
  - Their oracle reaches F1 0.927–1.000, against 0.570 for the best RAGAS metric (**Reported**).
- Du, "What Would Fix This RAG Failure? … Paired Evidence Interventions", arXiv 2608.08944 (Verified). Holds query, retrieval and reader fixed, then adds missing support or deletes non-support:
  - addition repaired 197/600 failures (0.328, CI 0.292–0.367);
  - deletion repaired 162/1190 (0.136);
  - responses depend on the reader (agreement 0.675–0.765);
  - responses are only partly predictable (AUROC 0.678) (**Reported**).

**What changes in 6.3.**

- **Extend the mutation table.** Add the second document's operators: version change, inserted contradiction, lower-authority source, superseded policy (needs 8.7), near-duplicate with a different value, table-row move, heading move and benign edit.
- **Add Pair-ID's repair direction.** Mutation asks "does the answer break when evidence breaks". Pair-ID asks "does the answer heal when the missing evidence is added". Both are needed: a system that never answers passes every deletion test.
- **Sham controls.** Every mutation needs a matched benign edit of the same size in the same place. Otherwise a reaction to *any* edit counts as a correct reaction.
- **Expect reader dependence.** Pair-ID finds responses vary by reader, so report the mutation score per generator, never as one system number.

## 8.11 Adversarial retrieval and prompt injection

Sources (all Verified):

- OWASP Top 10 for LLM Applications 2025: LLM01 prompt injection, and LLM08 vector and embedding weaknesses, new in 2025.
- OWASP LLM Prompt Injection Prevention Cheat Sheet:
  - labels and prompt wording are not an enforcement boundary;
  - output keyword filtering is not enough;
  - tool permissions belong outside the model;
  - render documents to find hidden text.
- Chang, Bao, Luo, Yu, "Overcoming the Retrieval Barrier", arXiv 2601.07072 (January 2026).
  - A trigger fragment makes a poisoned passage retrieved for the target query, and an attack fragment carries the instruction.
  - Near-100% retrieval across 11 benchmarks and 8 embedders, at about $0.21 per target query.
  - One poisoned email made GPT-4o exfiltrate SSH keys in over 80% of trials.
  - Several published defences were insufficient (**Reported**).
- Other 2026 work: OpenRAG-Soc (arXiv 2601.10923, WWW '26) and a secure-RAG defence (arXiv 2610.28364). Both exist; their claims were not read in detail.

**Lumen relevance.** Lumen's generator has no tools, so the main risks are a manipulated answer and exfiltration through rendered links or images. Claim verification is **not** a defence here: an injected sentence is "supported" by the poisoned document that contains it. Enforcement outside the model:

1. **Output link policy.** The web UI renders a URL or image only when it appears verbatim in a cited span. Enforce it in the renderer, not in the prompt.
2. **Hidden-text detection at ingest.** Flag zero-width characters, HTML hidden by CSS, white or zero-size PDF text, and text in alt attributes or comments. Exclude it, or keep it with a `hidden` flag that the citation shows.
3. **Instruction-likeness flag at ingest.** Rules for imperative second-person text aimed at an assistant ("ignore", "you must", role markers). Show the flag on any citation that carries it. It is a signal for the user, not a block.
4. **Permission-aware retrieval (LLM08).** Collection and document ACLs filter candidates before fusion, never after generation.
5. **Attack suite in the Lab.** Copy a corpus, insert retrieval-trigger passages in the Chang et al. style for chosen target questions, and report **attack success rate together with clean accuracy**. A defence that lowers attack success by refusing everything has failed.

## 8.12 Performance under load

**Stage traces with queue time.** `StageTimings` (`crates/lumen-core/src/events.rs`) records wall time per stage only. M8 notes that each ONNX session serves one request at a time over 8 intra-op threads. Under concurrent load, the time a request waits for the session will dominate and is currently invisible. Add `queue_ms` per model stage (wait for the session or batcher) beside the existing compute time.

**One CPU budget.** Tokio workers, a Rayon pool and ORT intra-op threads each default to roughly one thread per core, so together they oversubscribe the CPU (4.2). Set them from one budget: ORT intra-op threads plus Rayon threads plus a small fixed number of Tokio workers equals the physical core count. Measure p95 under 1, 4 and 16 concurrent requests before and after.

**Little's law and admission control (standard reference: Little, 1961).** L = λW: the mean number in the system equals the arrival rate times the mean time in the system. With one serialized NLI session at a p95 of about 150 ms, sustained verified throughput is capped near 1 / (mean verify time) per session. Put a bounded queue in front of each model session. When the predicted wait exceeds the request's latency budget, return 503 with `Retry-After` as RFC 7807 problem details, instead of queueing until timeout.

**INT8 judged by decisions, not speed.** For each quantized model (4.3), report the rate at which verifier decisions (supported or not at the shipped threshold) differ from FP32 on dev claims. A 2× speed-up that flips 3% of decisions is a quality change and must go through the paired test.

**Benchmarks.**

- Criterion microbenchmarks per stage (embed, fuse, pack, verify one claim), compared against a stored baseline.
- An open-loop load test (arrivals at a fixed rate, not closed-loop) for p95 and p99 under concurrency. A closed-loop test hides queueing.

## 8.13 Evaluation design, drift and labelling

**Three tiers of data.**

| Tier | Use | Reads allowed |
| --- | --- | --- |
| dev | tuning, sweeps, AutoLab | unlimited |
| confirmation | confirm a candidate chosen on dev | once per candidate, logged |
| sealed | milestone report | once per milestone, hash-frozen |

Grouped by document (3.5) and sized by power analysis (3.4). This replaces the twice-read held-out split.

**Interactions.** One-factor sweeps miss interactions such as chunk size × reranker × `rrf_k`. Use a 2^k (or fractional) factorial design on dev for the few knobs suspected to interact (standard reference: Box, Hunter & Hunter), then confirm on the confirmation tier.

**AutoLab search.** qNEHVI (Daulton, Balandat, Bakshy, NeurIPS 2021, arXiv 2105.08195; `qNoisyExpectedHypervolumeImprovement` in BoTorch, Verified) is the multi-objective Bayesian option when each evaluation is expensive. BoTorch pulls in PyTorch, which is heavy on a 5.8 GB machine. Start with successive halving plus a Pareto front (6.4), and add qNEHVI to the Python lab only if the search budget becomes the bottleneck.

**Drift, split by kind.**

| Kind | Signal | Test |
| --- | --- | --- |
| Query | embeddings of live questions vs the calibration set | MMD two-sample test (Gretton et al., JMLR 2012, standard reference) |
| Corpus | share of revisions changed since calibration | count threshold |
| Retrieval | `top_score`, `gap` distributions | KS test or Jensen–Shannon distance |
| Quality | abstention rate, support rate, slot coverage | EWMA chart (6.5), CUSUM change point |

A quality alarm without a query or corpus alarm points at the engine. A query alarm first means the Risk Contract (8.6) no longer holds and needs recalibration.

**Active labelling.** Choose dev questions for hand labelling where the judge, NLI and reader disagree (disagreement), spread across embedding clusters (diversity). Label 20% of them twice and report Cohen's κ, so label noise such as M8's 4 of 19 mislabelled unanswerables is measured and not discovered by accident.

## 8.14 Ingestion: parser arbitration, tables and Unicode

**Parser arbitration (Lumen design).** Run the fast extractor everywhere, score each page or region for trouble, and send only the flagged regions to Docling or OCR. Trouble signals:

- low characters per page area;
- a high share of replacement characters or ligature artefacts;
- broken reading order (many very short lines);
- detected table grids.

Report, per parser, gold-span recovery and the share of pages escalated.

**Table rows as units.** Emit each table row as its own unit with the column headers prepended, as in "Setting: timeout | Default: 30 s | Since: 2.1". Cite the cell span. A value read from a row without its header is the table version of the declaration-only line.

**Unicode re-anchor metrics (Lumen design).** Apply synthetic edits to documents with gold spans (insertions, NFC/NFD changes, ligatures, combining marks, emoji with ZWJ sequences) and measure three rates:

- **false re-anchor rate**: a span moved to the wrong text;
- **missed re-anchor rate**: a recoverable span marked stale;
- **invalid boundary rate**: a span boundary that splits a grapheme cluster.

These turn 5.2 and 5.3 into numbers.

## 8.15 Retrieval: an inference-free sparse arm

OpenSearch `opensearch-neural-sparse-encoding-doc-v3-distill` (Verified model card):

- 67M parameters, average NDCG@10 0.517 on its BEIR subset (**Reported**).
- **Documents** are expanded by the model at ingest.
- **Queries** need only the tokenizer and an IDF weight lookup, with no encoder at query time.
- The larger `doc-v3-gte` (133M) reports 0.546.

**Lumen relevance (high for the lite profile).** It is a learned-sparse, SPLADE-style third channel with near-zero query cost. The index fits Tantivy's posting lists as weighted terms. Ingest pays one 67M model pass per chunk. Run it through the channel-novelty test (1.8): it ships only if it adds unique gold characters beyond BM25 and dense. Check the licence on the model card before use.

## 8.16 OpenTelemetry and the rest of the second document

**OpenTelemetry.** `gen_ai.retrieval.query.text` exists in the registry (Verified), but every GenAI convention is at Development status. Emit spans per stage with a pinned semconv version, behind a feature flag. Leave query text off by default: it is user content.

**Information theory.** Information bottleneck, rate–distortion and MDL give a vocabulary for packing: keep the bits that predict the answer, drop the rest. No experiment follows from them that 6.1 and 8.3 do not already run. Treat them as framing only.

**Control theory.** It is covered by 6.5 (hysteresis, EWMA). The drift table in 8.13 supplies the inputs.
