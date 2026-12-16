# Self-learning engine: comparable systems (survey, 2026-12-16)

Purpose: find the strongest systems that do what one part of the self-learning engine (`docs/design/self-learning-engine.md`) does, record what each can do, its licence, and whether it can run under the house rules, and pick the ones a fair head-to-head can include. The head-to-head itself is preregistered in `docs/prereg/2026-12-16-capability-eval.md`; the harness is specified in `docs/eval/capability-plan.md`.

## Rules every candidate must meet to be run

- **Free.** No paid API, no paid GPU, no paid tier.
- **Hardware.** CPU only: a 5.8 GB RAM laptop, or a GitHub Actions `ubuntu-latest` runner (4 vCPU, 16 GB) with the memory cap of the build brief applied so the laptop limit is respected.
- **No local LLM.** A system that needs a generative language model to work (as a judge, an extractor or an optimiser) is not run. Encoder classifiers (BERT, RoBERTa, DeBERTa, ModernBERT, T5 encoders used as classifiers) are allowed, as in the existing `aggrefact` harness.
- **Licence.** Must allow running it for evaluation and publishing the numbers. Nothing from a candidate is vendored into the Apache-2.0 tree; competitor packages are installed only inside the evaluation job.
- **Data.** Dev splits only, and no dataset rows committed (house rules).

Licences below are marked **verified** when a cited source states them, and **to confirm** when the build must read the package's LICENSE file before running it (build brief, step 0).

## No single system does the whole loop

No open system found combines blind human review with planted controls, a labeller-reliability label model, certified per-collection thresholds, an anytime-valid drift alarm with automatic rollback, revision-aware verdict memory and gated adapters. The market splits into parts. So the comparison is **per capability**: each Lumen learner against the best free tool for that one job, on the same data. The whole-loop comparison is a feature matrix (below), marked as documented, not measured.

## Survey by capability

### A. Grounding checkers (the thing that learns)

These are the static floors: Lumen after learning should reach or pass the best of them on the same dev data.

| System | What it does | Licence | Runs under the rules? |
| --- | --- | --- | --- |
| Vectara HHEM-2.1-Open | T5-based premise-hypothesis consistency classifier, about 110M parameters, unlimited context, under 600 MB RAM at fp32 on CPU [1, 2] | Apache-2.0, **verified** [1] | Yes. Already in the `aggrefact` harness (`hhem`) |
| MiniCheck (RoBERTa-L, Flan-T5-L) | Sentence-level fact checker trained on synthetic data | MIT, **verified** (recorded in `benchmarks/aggrefact/run.py`) | Yes. Already in the harness |
| LettuceDetect (base 149M, large 395M) | ModernBERT token classifier trained on RAGTruth; span-level unsupported-token detection; reported example-level F1 79.22 on RAGTruth [3, 4] | MIT, **verified** [3, 4] | Yes on CPU. Trained on RAGTruth, so its result on the G1 RAGTruth floor is not a fair floor comparison (stated in the prereg) |
| AlignScore (base 125M, large 355M) | RoBERTa alignment function for factual consistency [5] | MIT for checkpoints, **verified** on the model card [5]; code to confirm | Yes if its pinned dependencies install within the job budget |
| Bespoke-MiniCheck-7B, Patronus Lynx, IBM Granite Guardian (2B, 8B) | LLM judges for groundedness [6] | various | **No**: generative LLMs (local LLM rule) |
| RAGAS, TruLens, DeepEval faithfulness | Claim checks by an LLM judge [7] | Apache-2.0 / MIT | **No**: need an LLM judge |

None of these learns from a deployment's feedback. They answer "what does a strong static checker score here", not "does the loop learn".

### B. Label models: turning noisy reviewers into trusted labels (design 5)

| System | What it does | Licence | Runs? |
| --- | --- | --- | --- |
| Crowd-Kit (Toloka) | Majority vote, Wawa, Dawid-Skene, GLAD, MACE, KOS and more, scikit-learn style API [8, 9] | Apache-2.0, **verified** [8, 9] | Yes, pure Python on CPU. **Shortlisted** |
| Snorkel `LabelModel` | Label model over labelling-function votes; can take reviewer votes as functions | Apache-2.0, to confirm | Yes; second-tier, only if Crowd-Kit's DS and GLAD are both run first |
| cleanlab | Confident learning: ranks likely label errors [10] | AGPL-3.0, **verified** [10] | Runs in CI as an external tool (never vendored, never imported by `lumen_lab`). Compared only for 5.5 label hygiene, optional |
| Langfuse annotation queues | Human scores and comments on traces; queue assignment; calibrating an LLM judge against reviewer labels [11, 12] | MIT for the open product, **verified** [12] | Feature matrix only: it collects feedback and does not learn from it; its judge calibration needs an LLM |
| Argilla, Label Studio | Labelling tools | Apache-2.0, to confirm | Feature matrix only |

Crowd-Kit is the fair rival for S3: it aggregates the same votes with the classical models Lumen's label model extends. What Lumen adds (planted controls, pessimistic 5% weights, the two-person rule for loosening labels, difficulty bands) is exactly what the head-to-head can test.

### C. Calibration and certified thresholds (L1, design 6.1)

| System | What it does | Licence | Runs? |
| --- | --- | --- | --- |
| MAPIE | Conformal prediction and risk control, including Learn-then-Test [13, 14] | BSD-3-Clause, **verified** [13] | Yes. **Shortlisted** for the certified cut |
| crepes | Conformal classifiers and predictive systems; exchangeability martingales [15] | BSD-3-Clause, **verified** [15]; Venn-Abers support to confirm | Yes. **Shortlisted** as a Venn-Abers source if the pinned version has it; otherwise the `venn-abers` package (to confirm) |
| scikit-learn `CalibratedClassifierCV` (Platt, isotonic) | Plain calibration | BSD-3-Clause | Yes. **Shortlisted** as the everyday baseline |

### D. Drift detection and performance monitoring (6.1 c, G6)

| System | What it does | Licence | Runs? |
| --- | --- | --- | --- |
| NannyML | CBPE: estimates performance without labels from calibrated scores; univariate and multivariate drift [16, 17] | Apache-2.0, **verified** [16] | Yes. **Shortlisted**. It uses no labels, which is a real advantage the result must state |
| Page-Hinkley / CUSUM on audit errors | Classical sequential change detectors | n/a (harness implementation of the textbook rule) | Yes. **Shortlisted** as the classical labelled baseline |
| Evidently | Drift reports and tests | Apache-2.0, to confirm | Feature matrix only: it reports drift and does not roll a model back |

### E. Verdict memory (L0, design 6.4)

| System | What it does | Licence | Runs? |
| --- | --- | --- | --- |
| GPTCache | Exact and embedding-similarity cache of answers keyed by the query, with a similarity threshold [18, 19] | MIT, **verified** on the docs badge [18]; LICENSE file to confirm | Yes with a local ONNX or sentence-transformers embedder. **Shortlisted**: the closest LLM-free analogue of exact plus near memory |
| Mem0, Zep/Graphiti, Letta | Agent memory: facts extracted from conversations [20] | Apache-2.0 [20] | **No**: memory extraction needs an LLM [20] |

### F. Re-ranking from feedback (L2, design 6.2)

| System | What it does | Licence | Runs? |
| --- | --- | --- | --- |
| LightGBM LambdaRank | Gradient-boosted listwise ranker; position-bias correction from a per-row position input, after Unbiased LambdaMART [21, 22] | MIT, to confirm | Yes. **Shortlisted**, with and without the position input |
| Metarank | Online re-ranking service that learns LambdaMART from click events [23, 24] | Apache-2.0, **verified** [23] | Runs (JVM), but its learner is the same LambdaMART class as LightGBM. Not run; LightGBM stands in for its learner, and its serving features (feature store, personalisation) are matrix-only |
| LlamaIndex embedding adapters | A linear or small-network adapter on query embeddings, fitted from query-context pairs [25] | MIT, to confirm | Its documented flow generates the pairs with an LLM [25]. Could run on Lumen's labelled pairs, but it changes the embedding, not a re-ranking score. Second tier, not shortlisted |
| OpenSearch / Elasticsearch LTR plugins | Feature-based LTR inside a search engine | Apache-2.0 / mixed | Need a search cluster; same learner class as LightGBM. Matrix only |

### G. Adapting the checker (L3, design 6.3)

| System | What it does | Licence | Runs? |
| --- | --- | --- | --- |
| Plain PEFT LoRA fine-tune | What a team does by default: LoRA on its feedback, no rehearsal, no EWC, no L2-SP | Apache-2.0, to confirm | Yes on CPU for a small DeBERTa. **Shortlisted** as the "naive fine-tune" rival |
| SetFit | Few-shot classifier: contrastive fine-tune of a sentence-transformer plus a logistic head [26, 27] | Apache-2.0, **verified** on mirrors [26]; canonical LICENSE to confirm | Yes with a MiniLM-class body. **Shortlisted** |

### H. Privacy and sharing (A21 local side, design 9)

| System | What it does | Licence | Runs? |
| --- | --- | --- | --- |
| Presidio (analyzer, anonymizer) and presidio-research | PII detection and redaction; an evaluation toolkit [28, 29] | MIT, **verified** on several listings [28, 29] | Yes, with the small spaCy model. **Shortlisted** for redaction |
| Consent, signed packages, withdrawal | — | — | No free comparable system found; conformance only |

### I. Learning to learn (recipe evolution, design 9.4)

| System | What it does | Licence | Runs? |
| --- | --- | --- | --- |
| Optuna (TPE, random) | Hyperparameter search [30] | MIT, to confirm | Yes. **Shortlisted** at an equal number of fitness evaluations |
| Ray Tune population-based training | Population search | Apache-2.0, to confirm | Heavy for a 12-parameter recipe; not shortlisted |

## Shortlist and why

| Lumen capability | Rival(s) run | Why these |
| --- | --- | --- |
| Checker after learning | HHEM-2.1-Open, MiniCheck-RoBERTa-L, MiniCheck-Flan-T5-L, LettuceDetect-base; AlignScore-base if it installs | The strongest free CPU checkers; three already run in the house harness |
| Label model (S3) | Crowd-Kit MV, Wawa, DS, GLAD, MACE | The standard open aggregation models, same inputs |
| L1 calibration and cut | MAPIE LTT, Venn-Abers (crepes or `venn-abers`), scikit-learn Platt and isotonic | Same statistical family; the difference is the noise charge, hierarchy and drift control |
| Drift alarm | NannyML CBPE, Page-Hinkley on audit errors | The best-known open monitor and the classical rule |
| L0 memory | GPTCache exact and similarity | The only LLM-free open verdict-or-answer memory found |
| L2 re-ranker | LightGBM LambdaRank, with and without position correction | The standard learner behind Metarank and the search-engine LTR plugins |
| L3 adapters | Plain LoRA, SetFit | What a team would do without Lumen's forgetting controls |
| Redaction | Presidio | The standard open redactor |
| Recipe evolution | Optuna TPE, random search | The standard tuners at equal budget |

## Where a fair comparison is impossible

- **LLM-based systems** (RAGAS, TruLens, DeepEval, Lynx, Granite Guardian, Bespoke-MiniCheck-7B, Mem0, Zep, Letta, DSPy optimisers): they need a local LLM, which the rules forbid, or a paid API.
- **Closed services** (LangSmith, Vectara's commercial HHEM, Galileo Luna, Patronus): no free self-hosted build; their claims cannot be reproduced.
- **The whole loop on real traffic**: learn-sim simulates reviewers from measured parameters. No rival is run on real users either, so the comparison is fair, but it is a simulation. The repeat rate of real traffic (PM-12) is unknown.
- **Commons (S9) and federated adapters (F9)**: not built in this repository and need many deployments; nothing to compare.
- **Serving infrastructure** of Metarank, OpenSearch LTR or Langfuse: different products; compared in the feature matrix only.

## Feature matrix (documented, not measured)

Cells say what the cited documentation describes; "—" means not found in the cited documentation, not proven absent.

| Capability | Lumen (design) | Langfuse [11, 12] | Crowd-Kit [8] | MAPIE [13] | NannyML [16] | GPTCache [18] | Metarank [23] |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Human review queue | blind, planted controls | queues, assignments | — | — | — | — | — |
| Reviewer reliability model | Dawid-Skene with control anchors | — | DS, GLAD, MACE | — | — | — | — |
| Certified threshold (risk control) | LTT per collection, label-noise charge | — | — | LTT, RCPS | — | — | — |
| Drift alarm | e-process, anytime-valid | — | — | — | CBPE, drift tests | — | — |
| Automatic rollback | yes (G6) | — | — | — | — | — | — |
| Remembered verdicts | exact, revision-invalidated, gated | — | — | — | — | query cache, similarity | — |
| Learns ranking from feedback | logistic, zero default, opt-in exploration | — | — | — | — | — | LambdaMART from clicks |
| Adapts the checker | head, BitFit, LoRA with rehearsal and EWC | — | — | — | — | — | — |
| Consent and sharing | per claim, signed, withdrawable | — | — | — | — | — | — |
| Needs an LLM | no | for judge evals | no | no | no | no (embedder) | no |

## References

1. Vectara, HHEM model card, https://huggingface.co/vectara/hallucination_evaluation_model
2. Vectara, "HHEM 2.1: a better hallucination detection model", https://www.vectara.com/blog/hhem-2-1-a-better-hallucination-detection-model
3. Kovács and Recski, "LettuceDetect: A Hallucination Detection Framework for RAG Applications", arXiv:2502.17125, https://arxiv.org/abs/2502.17125
4. LettuceDetect README, https://raw.githubusercontent.com/KRLabsOrg/LettuceDetect/main/README.md
5. Zha et al., "AlignScore", ACL 2023, https://aclanthology.org/2023.acl-long.634.pdf ; model card https://huggingface.co/yzha/AlignScore
6. Padhi et al., "Granite Guardian", arXiv:2412.07724, https://arxiv.org/abs/2412.07724
7. Langfuse, "How to evaluate RAG faithfulness with LLM-as-a-judge", https://langfuse.com/resources/engineering/rag-faithfulness-evaluation
8. Crowd-Kit on PyPI, https://pypi.org/project/crowd-kit ; repository https://github.com/Toloka/crowd-kit
9. Ustalov et al., "Learning from Crowds with Crowd-Kit", JOSS 2024, https://joss.theoj.org/papers/10.21105/joss.06227.pdf
10. cleanlab FAQ (licence), https://docs.cleanlab.ai/v2.1.0/tutorials/faq.html ; repository https://github.com/cleanlab/cleanlab
11. Langfuse, annotation queues, https://langfuse.com/docs/evaluation/evaluation-methods/annotation-queues
12. Langfuse, "Open-sourcing the Langfuse product", https://langfuse.com/blog/2025-06-04-open-sourcing-langfuse-product
13. MAPIE documentation, https://mapie.readthedocs.io/en/latest/ ; repository https://github.com/scikit-learn-contrib/MAPIE
14. Angelopoulos et al., "Learn then Test", arXiv:2110.01052, https://arxiv.org/abs/2110.01052
15. Boström, "crepes: a Python package for generating conformal regressors and predictive systems", COPA 2022, https://cml.rhul.ac.uk/copa2022/papers/COPA2022_paper_11.pdf
16. NannyML repository, https://github.com/NannyML/nannyml
17. Białek et al., "Estimating Model Performance Under Covariate Shift Without Labels", arXiv:2401.08348, https://arxiv.org/abs/2401.08348
18. GPTCache documentation, https://gptcache.readthedocs.io/en/latest/
19. Bang, "GPTCache: An Open-Source Semantic Cache for LLM Applications", NLP-OSS 2023, https://aclanthology.org/2023.nlposs-1.24.pdf
20. Mem0 on PyPI, https://pypi.org/project/mem0ai
21. LightGBM, Advanced Topics (position bias), https://lightgbm.readthedocs.io/en/stable/Advanced-Topics.html
22. Hu et al., "Unbiased LambdaMART", WWW 2019, arXiv:1809.05818, https://arxiv.org/abs/1809.05818
23. Metarank repository, https://github.com/metarank/metarank
24. Metarank, "Building an open-source online LTR engine", https://metarank.github.io/haystack-eu22
25. LlamaIndex, "Finetuning an adapter on top of any black-box embedding model", https://developers.llamaindex.ai/python/examples/finetuning/embeddings/finetune_embedding_adapter/
26. SetFit repository, https://github.com/huggingface/setfit
27. Tunstall et al., "Efficient Few-Shot Learning Without Prompts", arXiv:2209.11055, https://arxiv.org/abs/2209.11055
28. Presidio, https://microsoft.github.io/presidio ; FAQ https://microsoft.github.io/presidio/faq/
29. presidio-evaluator on PyPI, https://pypi.org/project/presidio-evaluator/
30. Optuna samplers reference, https://optuna.readthedocs.io/en/latest/reference/samplers/index.html
