# Research notes: the LLM-AggreFact leaders (2026-12-13)

These notes back `docs/plans/2026-12-beat-the-market.md`. Every external figure has a source URL and the date it was read. Figures are the authors' own unless a Lumen run is named. Where a page was read only partly, the item says so. Nothing here is a Lumen claim, and no row of the claims ledger rests on it.

The owner named five checkers to study: GauntletScore, Decido-1, Bespoke-MiniCheck-7B, Claude 3.5 Sonnet and MiniCheck-Flan-T5-L. Each one is covered below, followed by the encoders that fit a 6 GB laptop.

## The leaderboard

Source: <https://llm-aggrefact.github.io/>, read 2026-12-13. The page gives no last-updated date. Its intro says that 51 models are available, and the fetched table showed 23 of them. Scores are balanced accuracy per dataset, averaged without weights over the 11 datasets. The page does not describe each entry's context window or threshold.

| Entry | Size | Average | CNN | XSum | MediaS | MeetB | WiCE | REVEAL | ClaimVerify | FactCheck | ExpertQA | LFQA | RAGTruth |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| GauntletScore | not stated | 79.5 | 76.5 | 74.9 | 74.7 | 80.4 | 81.9 | 90.6 | 77.5 | 80.9 | 60.0 | 89.3 | 87.8 |
| GauntletScore Sovereign 1.0 | not stated | 79.5 | 75.1 | 76.1 | 74.7 | 83.1 | 81.2 | 91.7 | 80.0 | 76.4 | 59.6 | 89.2 | 87.9 |
| nimble-v4-max | 27B | 79.5 | 67.6 | 78.6 | 73.3 | 82.4 | 87.1 | 89.0 | 75.9 | 80.2 | 60.4 | 89.0 | 90.5 |
| Decido-1 Grounding | not stated | 79.2 | 70.1 | 76.5 | 73.4 | 81.9 | 82.8 | 90.1 | 80.0 | 79.4 | 59.6 | 89.3 | 87.9 |
| Clef | 27B | 79.0 | 67.3 | 75.7 | 75.3 | 81.1 | 85.8 | 89.6 | 78.6 | 80.8 | 59.0 | 89.0 | 87.3 |
| Decido-1 | 26B (4B active) | 78.5 | 69.7 | 77.2 | 70.8 | 81.2 | 84.5 | 89.0 | 75.1 | 79.5 | 60.8 | 88.3 | 87.7 |
| Bespoke-MiniCheck-7B | 7B | 77.4 | 65.5 | 77.8 | 76.0 | 78.3 | 83.0 | 88.0 | 75.3 | 77.7 | 59.2 | 86.7 | 84.0 |
| Claude-3.5 Sonnet | not stated | 77.2 | 67.6 | 75.1 | 73.4 | 84.6 | 77.7 | 89.1 | 71.4 | 77.8 | 60.9 | 85.6 | 86.1 |
| Granite Guardian 3.3 | 8B | 76.5 | 67.0 | 74.9 | 74.0 | 78.6 | 76.6 | 89.6 | 75.9 | 76.1 | 59.6 | 86.9 | 82.2 |
| FactCG-DeBERTa-L | 0.4B | 75.6 | 70.1 | 73.9 | 72.3 | 74.3 | 74.2 | 88.4 | 78.5 | 72.1 | 59.1 | 86.7 | 82.3 |
| MiniCheck-Flan-T5-L | 0.8B | 75.0 | 69.9 | 74.3 | 73.6 | 77.3 | 72.2 | 86.2 | 74.6 | 74.7 | 59.0 | 85.2 | 78.0 |

MiniCheck-RoBERTa-L, MiniCheck-DeBERTa-L and HHEM-2.1-Open were not among the rows fetched. They may be among the 28 rows the table did not show.

Leaderboard and Lumen figures cannot be compared directly. Lumen's figures (claims 81 to 83) come from at most 1,000 claims per subset, seed 0, scored in Lumen's own harness. The leaderboard uses the full test split of 29,320 claims, and each entry uses its own pipeline. MiniCheck-Flan-T5-L is 75.0 on the leaderboard, 74.7 in its paper, and 74.4 in Lumen's harness.

Two observations run across all eleven entries:

- ExpertQA is between 59.0 and 60.9 for every entry. No checker, at any size, separates it.
- The gap between a 0.4B encoder and the 79.5 top is largest on MeetB (+6 to +9), WiCE (+7 to +13), FactCheck (+4 to +9) and RAGTruth (+5 to +8). On CNN, FactCG-DeBERTa-L (70.1) matches or beats every entry except GauntletScore.

## GauntletScore and GauntletScore Sovereign 1.0

Sources: <https://arxiv.org/abs/2611.22027> (HTML v1 read on 2026-12-13, about the first 40k of 57.5k characters verbatim, the rest through an extracted summary) and <https://arxiv.org/abs/2612.01008> (HTML read in full on 2026-12-13). Product site: <https://www.gauntletscore.com/>.

- **Who.** Both papers are by Hobbs and Hinson, founders and shareholders of Genstrata Inc., which sells the product. The work is self-funded and patent pending. Neither paper is peer reviewed.
- **Method, hosted version.** Three hosted readers from three providers answer typed closed questions about each part of the claim. Two of them are fast, cheap "decision models" and the third is a frontier model. The answers go into an evidence ledger, and a bounded Bayesian scorer combines them. A contradiction counts only when two readers agree. Multi-sentence claims are read one sentence at a time. No document chunking is described: readers see the whole document. Rules, thresholds and prompts were chosen on the dev split, and test was run once.
- **What buys the accuracy.** The engine scored 79.51, Reader A alone 77.85 and Reader B alone 77.34. Most of that lead is CNN, at +9.3 over Reader A, which the paper attributes to reading claims sentence by sentence. On a 2,992-claim sample, Reader C (the frontier model) alone scored 79.63 against the engine's 80.00, a difference of +0.37 [-0.66, +1.37]. A single frontier LLM therefore nearly equals the whole engine.
- **Sovereign 1.0.** Three open-weight judges, with task adapters the authors trained, from two US developers, run on one 96 GB GH200. The judges are not named. A fixed rule combines their verdicts. It scored 79.55, against the hosted engine's 79.51 on the same claims (difference +0.04 [-0.76, +0.83]). It used 8.4 GPU-hours for 29,320 claims, about 58 claims per minute at the concurrency used. Per-claim latency and cost are not reported.
- **Not released.** The engine code, prompts, rules, thresholds, model names and adapters are closed. Only the per-claim verdicts and the scoring scripts are published.
- **Self-hosted and commercial use.** The hosted version calls commercial APIs. Sovereign needs a 96 GB GPU and is sold to customers.
- **For Lumen.** This is not a checker Lumen can match on a 6 GB CPU. The one transferable idea, reading multi-sentence claims sentence by sentence, is already how Lumen works (`crates/lumen-verify/src/claims.rs`). Lumen's CNN problem is the all-sentences rule combined with a weak sentence model; claim 83 records an AUROC of 0.524 on CNN.

## Decido-1 and Decido-1 Grounding

Sources: <https://huggingface.co/decido-ai/decido-1-26b-a4b> and <https://getdecido.ai/research/grounding>, both read on 2026-12-13.

- **Decido-1.** Gemma-4-26B-A4B-it (mixture of experts, 26B parameters in total, about 4B active per token) with a merged LoRA (r16 on attention, MLP, router and all 128 experts). It returns label probabilities read from next-token logits, with a temperature for each question type. The grounding prompt asks whether the document fully supports the claim. One global threshold of 0.5 is used, and documents are passed whole, up to 32k tokens on the laptop build.
- **Training.** About 440k questions over two LoRA rounds. The loss mixes 0.7 gold labels with 0.3 soft labels from a 27B Qwen teacher, so it is partly distillation. Data includes train splits of MASSIVE, VitaminC and others. Per-source licences are in a `NOTICE` file that was not read. The card says no Claude, GPT or LLM-AggreFact data was used.
- **Licence.** Apache-2.0 for the weights and code. The base model is also listed as Apache-2.0.
- **Cost to run.** About 30 GB of RAM on CPU, and the Q8_0 GGUF file is 26.9 GB. On an Apple M4 Pro CPU (10 threads), a 1k-token document with 5 questions takes 4.14 s at p50 and 4.26 s at p95, plus about 97 s to load. On the Mac GPU it takes 1.1 s. No 4-bit build is published.
- **Results.** Decido-1 scored 78.5 [77.6, 79.5]. Decido-1 Grounding scored 79.3 (the leaderboard shows 79.2) [78.2, 80.2]. Grounding is a separate, proprietary, GPU-only system that is not public; its size and recipe are not stated. The authors scored four configurations on test, ranging from 77.9 to 79.3, and report the best.
- **Smaller family members** (six-benchmark mean, not LLM-AggreFact): Fast (Qwen3-1.7B, about 8 GB of RAM) scored 73.01 against Decido-1's 85.38. Ultra (Qwen3-0.6B, about 4 GB of RAM) scored 62.16.
- **For Lumen.** Decido-1 is the most accurate checker anyone can self-host with a commercial licence, but it needs about 5 times the RAM of a 6 GB laptop and takes about 20 times Lumen's p50. Its sub-8 GB variants lose more than 12 points on its own suite. Decido-1 could serve as a teacher for distillation if the `NOTICE` licences allow it (stage B0 of the plan).

### Decido-1's `NOTICE` (read on 2026-12-13)

Source: <https://huggingface.co/decido-ai/decido-1-26b-a4b/blob/main/NOTICE>. The `NOTICE` lists train splits only.

- **Licences, as listed there:**
  - SNLI, CC BY-SA 4.0
  - MultiNLI, CC BY 3.0, CC BY-SA 3.0 or MIT
  - WANLI, CC BY 4.0
  - Open-Jev, CC0, with its WANLI part CC BY 4.0
  - VitaminC, CC BY-SA 3.0
  - BoolQ, CC BY-SA 3.0
  - tasksource typed decisions, the commercial-use rows only
  - ANLI, CC BY-NC 4.0
  - assorted QA, intent and classification sets under MIT, Apache-2.0 or CC BY
- **Teacher and exclusions.** 30% of the soft targets come from a 27B Qwen model under Apache-2.0. Claude and Jev outputs and benchmark test splits are listed as not used.
- **Base model.** Gemma-4-26B-A4B-it, shown as Apache-2.0 on <https://huggingface.co/google/gemma-4-26B-A4B-it>. The linked licence text at <https://ai.google.dev/gemma/docs/gemma_4_license> was not read.
- **Using outputs to train other models.** Neither page says anything restricting it.
- **ANLI.** It is the only non-commercial source listed. The `NOTICE` does not say how its term relates to the weights or to their outputs.

## The other entries above 75.0

- **nimble-v4-max** (79.5): a third-party page (<https://www.madebyagents.com/models/nimble-v4-max-27b>, read on 2026-12-13) describes it as a 27B decision model from Bespoke Labs built on a Qwen 27B model. No released weights or licence were found in that pass; stage B0 below found both. A blog post says an earlier 9B Nimble release was non-commercial (<https://www.orcarouter.ai/blog/nimble-v3>).
- **Clef** (79.0): no model page or licence found by search on 2026-12-13.

## Bespoke-MiniCheck-7B

Source: <https://huggingface.co/bespokelabs/Bespoke-MiniCheck-7B>, read on 2026-12-13.

- **Model.** Fine-tuned from `internlm/internlm2_5-7b-chat` on 35K examples: 21K from ANLI and 14K synthetic (7K C2D and 7K D2C), generated by Llama-3.1-405B-Instruct and curated by Bespoke Labs. Claims are checked one sentence at a time, and documents are chunked only above 32K tokens. The card claims over 500 documents per minute on one A6000 with vLLM.
- **Licence.** CC BY-NC 4.0. Commercial use requires contacting the company.
- **Score.** 77.4 on the leaderboard. The card shows only a chart.
- **For Lumen.** It cannot be shipped (non-commercial licence) and does not fit 6 GB. The lesson is that the same 35K recipe moves from 75.0 at 0.8B to 77.4 at 7B. Model size buys about 2.4 points once the data is fixed.

## Claude 3.5 Sonnet

Sources: the leaderboard row above. Search results read on 2026-12-13 (<https://docs.anthropic.com/en/docs/about-claude/model-deprecations>, <https://docs.anthropic.com/en/release-notes/api>) say that both API snapshots were deprecated and retired in October 2025, and third-party listings give its last price as $3 per million input tokens and $15 per million output tokens. Anthropic's own pricing page as read did not list the model, so the price is unconfirmed.

- **Score.** 77.2 on the leaderboard, as a prompted judge with no fine-tuning.
- **For Lumen.** The model can no longer be bought, and it never could be self-hosted. It shows what a hosted frontier LLM scores as a judge, which is what stage 7's cascade to a judge (`JUDGE_API_KEY`, open item G4) would add. A current model would have to be measured on dev before any figure is stated.

## MiniCheck (Tang, Laban and Durrett, EMNLP 2024)

Sources: <https://arxiv.org/abs/2404.10774> (HTML v2 read on 2026-12-13, verbatim through the D2C construction and through an extracted summary after it), <https://huggingface.co/datasets/lytang/C2D-and-D2C-MiniCheck>, <https://huggingface.co/lytang/MiniCheck-Flan-T5-Large> (search result, read on 2026-12-13), and <https://github.com/Liyan06/MiniCheck>. Items marked *summary* need checking against the PDF before any of them is quoted publicly.

- **C2D (claim to document).** GPT-3.5 splits a human-written claim into atomic facts. For each fact, GPT-4 writes two sentences that support it only together, then writes a document containing all of those sentences. Negatives are made by removing one sentence of one pair, and a negative is kept only if a GPT-4 entailment check agrees that the fact is now unsupported. Every subset of the atomic facts becomes a subclaim with a derived label. *Summary:* 7,076 examples, 42% negative; 53% of candidate negative documents were rejected because they still supported the claim.
- **D2C (document to claim).** A human-written document is split into three chunks, and GPT-4 summarises each one in a sentence. Each sentence of a chunk is removed in turn, and GPT-4 entailment relabels every atomic fact. Claims are also paired with the other chunks. *Summary:* 7,319 examples, 65% negative; source documents are recent news articles.
- **Models.** MiniCheck-RBTA is RoBERTa-large starting from AlignScore, trained on the 14K synthetic examples only. MiniCheck-DBTA is DeBERTa-v3-large and MiniCheck-FT5 is Flan-T5-large (0.8B); both are trained on 21K ANLI plus the 14K synthetic examples.
- **Inference.** *Summary:* documents are cut at sentence boundaries into chunks of about 400 tokens (500 words for FT5), and each claim is scored against every chunk. Taking the maximum over documents is the paper's formal definition of support; this pass did not confirm how chunk scores are combined (the GitHub code will settle it). The threshold is fixed at 0.5. Claims are checked sentence by sentence.
- **Ablations, FT5, average on LLM-AggreFact** (*summary*, check against Table 6): all data 74.7, without C2D 72.7, without D2C 71.5, ANLI alone 59.9. The synthetic data is worth up to about 15 points; architecture changes do not come close.
- **Decomposition.** *Summary:* atomic-fact decomposition did not help consistently (FT5 74.7 to 73.3) and cost 2 to 4 times the compute. Lumen's own stage 3 found the same (`benchmarks/results/aggrefact-2026-12-08-stage3-atoms.md`).
- **Cost.** *Summary:* $0.24 for the 13K-claim test set on A6000 GPUs, against $107 for GPT-4. No CPU latency is reported. Lumen's own measurement is 2.76 s at p50 on a 4-core runner (claim 82).
- **Licences.** The FT5 card and the C2D/D2C dataset card say MIT. ANLI is CC BY-NC 4.0 (<https://huggingface.co/datasets/facebook/anli>, <https://github.com/facebookresearch/anli>, read on 2026-12-13). The synthetic text is GPT-4 output written from news articles and from web pages cited by Wikipedia. ADR 0019's rule (data terms must allow commercial use and be disclosed) therefore excludes ANLI and leaves the C2D/D2C text doubtful. Lumen's own stage 8 already excluded both (`benchmarks/train/README.md`).

## Encoders that fit a 6 GB laptop

- **FactCG-DeBERTa-L** (0.4B; 75.6 on the leaderboard with per-dataset thresholds tuned on dev): trained on graph-based multi-hop synthetic data (NAACL 2025, <https://aclanthology.org/2025.naacl-long.258>, read on 2026-12-13). The weights' licence was not found on the model card (<https://huggingface.co/yaxili96/FactCG-DeBERTa-v3-Large>). Lumen's export of this model scored at chance (51.9) on dev (`benchmarks/results/aggrefact-2026-12-08-checkers-dev.md`). That is an export fault, not a fact about the model.
- **LettuceDetect** (ModernBERT-base and -large, 8k context, token classification trained on RAGTruth; <https://arxiv.org/abs/2502.17125>, read via search on 2026-12-13): 79.2 example-level F1 on RAGTruth. Its training data is RAGTruth, whose QA passages are MS MARCO (non-commercial; ADR 0019). No LLM-AggreFact figure was found.
- **Lumen's own dev measurements in the same harness** (`benchmarks/results/aggrefact-2026-12-08-checkers-dev.md`, margins replayed): MiniCheck-RoBERTa-L 70.6, HHEM-2.1-Open 69.5 and the default 65.8, at 24 and 7 times the default's median time per claim. MiniCheck-RoBERTa-L reaches 73.2 on test when run on its own. Inside Lumen's premise selection it reaches 70.6 on dev. The splits differ, so this suggests, but does not show, that Lumen's premise selection costs a strong model accuracy. Stage B5 of the plan tests it.

## Not researched in this pass

At the owner's direction this pass covered the five checkers above. Not re-read: HHEM-2.1-Open's recipe, Lynx, AlignScore, Granite Guardian, nimble-v4-max, Clef, ModernBERT against DeBERTa-v3 for NLI, and early-exit or INT4 inference. Stages B0 and B8 of the plan read what they need.

## Stage B0: licence reading (all read on 2026-12-13)

The verdicts are in ADR 0026's data table. Lumen takes no legal position (ADR 0019). Quoted or summarised terms are what each page says. "Outputs" means any term on model outputs or derived training data.

### Gold data

| Source | Read at | Says | Commercial | Duties | Outputs or derived data |
| --- | --- | --- | --- | --- | --- |
| VitaminC | <https://huggingface.co/datasets/tals/vitaminc>, <https://github.com/TalSchuster/VitaminC> (`LICENSE`) | card: CC BY-SA 3.0; repository: MIT | yes | attribution, share-alike | adaptations under share-alike |
| WANLI | <https://huggingface.co/datasets/alisawuffles/WANLI>, <https://arxiv.org/abs/2201.05955> | card: CC BY 4.0; no `LICENSE` file at the root of <https://github.com/alisawuffles/wanli> | yes | attribution | none in the licence; see below |
| Open-Jev | <https://huggingface.co/datasets/ZefanCai/Open-Jev> (card, `THIRD_PARTY_NOTICES.md`) | CC0-1.0 generated records, MIT code; Wikispeedia rows left out | yes | none for CC0 records | none |
| Open-Jev-v1.1 | <https://huggingface.co/datasets/ZefanCai/Open-Jev-v1.1> (`LICENSE-DATA.md`, `THIRD_PARTY_NOTICES.md`) | CC0-1.0 generated records; 101,207 WANLI-derived rows under CC BY 4.0 | yes | WANLI attribution and notice of changes | none |
| tasksource-jev-typed-decisions | <https://huggingface.co/datasets/tasksource/tasksource-jev-typed-decisions> (card, `sources.yaml`) | `license: other`, mixed; `license_use` is "not legal clearance" | per source | per source | per source |
| tasksource procedural-typed-decisions | <https://huggingface.co/datasets/tasksource/procedural-typed-decisions> | Apache-2.0 | yes | licence notice | none |
| FEVER | <https://fever.ai/download/fever/license.html>, <https://fever.ai/dataset/fever.html> | Wikipedia article terms, else CC BY-SA 3.0 | yes | attribution, share-alike | adaptations under share-alike |
| FEVER-NLI | <https://github.com/easonnie/combine-FEVER-NSMN> (`LICENSE`, `other_resources/nli_fever.md`), <https://huggingface.co/datasets/pietrolesci/nli_fever> | repository: MIT; no statement names the data file | not stated for the file | not stated | not stated |
| DocNLI | <https://github.com/salesforce/DocNLI> (`LICENSE.txt`), <https://arxiv.org/abs/2106.09449> | BSD-3-Clause; data includes ANLI (CC BY-NC 4.0) and CNN/DailyMail | not for the ANLI part | BSD notice | not stated |

`sources.yaml` of tasksource-jev-typed-decisions lists 754 entries, 440 marked `commercial`. Among the commercial ones: `wandb/RAGTruth-processed`, `tasksource/wice`, `tasksource/doc-nli` and `tals/vitaminc`. RAGTruth's QA passages are MS MARCO (ADR 0019). Decido-1's `NOTICE` says it used the commercial rows of this set.

**OpenAI's terms when WANLI was generated (3 to 5 November 2021).** Not read, so unverified. The session's fetch tool refuses web.archive.org, and two web searches returned only later versions and commentary. The earliest dated policy page reached was the sharing and publication policy, updated 14 November 2022 (<https://openai.com/policies/sharing-publication-policy/>), which is after the generation dates. The restriction on using output to develop competing models appears in later terms (for example <https://openai.com/policies/aug-2023-business-terms/>, seen as a search summary). WANLI's authors publish it under CC BY 4.0.

**MiniCheck's MIT label on GPT-4 text.** The MIT label is the authors' grant. The text is GPT-4 output written from news and web pages whose terms the card does not name, so it does not meet P-B0's rule that a source names its data's terms. It stays out of shipped models.

### Documents

| Source | Read at | Says | Commercial | Duties |
| --- | --- | --- | --- | --- |
| Wikipedia | <https://en.wikipedia.org/wiki/Wikipedia:Copyrights> | CC BY-SA 4.0 and GFDL | yes | attribution, share-alike |
| Wikinews | <https://en.wikinews.org/wiki/Wikinews:Copyright> | CC BY 2.5 from 25 September 2005 to 15 December 2024, CC BY 4.0 after, public domain before | yes | attribution to "Wikinews". The site is now read-only (<https://en.wikinews.org/wiki/Main_Page>) |
| Project Gutenberg | <https://www.gutenberg.org/policy/license.html>, <https://www.gutenberg.org/policy/terms_of_use.html> | text unrestricted by US copyright may be used freely once the licence and every Project Gutenberg reference are removed; royalties apply to charged copies under the trademark; automated access only through mirrors | yes, after removal | none after removal; laws outside the US differ |
| US federal works | <https://www.law.cornell.edu/uscode/text/17/105>, <https://www.usa.gov/government-copyright> | no copyright under Title 17; sites can carry third-party material; state and local works are not covered | yes | no implied endorsement, no agency marks |

### Where the AggreFact documents come from

From the MiniCheck paper, appendix C (<https://arxiv.org/html/2404.10774v2>), and each subset's own paper.

| Subset | Documents | Overlap with the cleared sources |
| --- | --- | --- |
| AggreFact-CNN, -XSum | CNN/DailyMail, BBC (XSum) | none named |
| TofuEval MediaSum | NPR and CNN interviews (<https://arxiv.org/abs/2103.06410>) | none named |
| TofuEval MeetingBank | city council meetings | municipal, not federal |
| WiCE | web pages cited by Wikipedia claims, fetched from Common Crawl (<https://arxiv.org/abs/2303.01432>, <https://github.com/ryokamoi/wice>, `LICENSE.md`: CC BY-SA text, Common Crawl terms, ODC-BY annotations) | claims are Wikipedia; pages can be anything |
| REVEAL | Wikipedia paragraphs (<https://arxiv.org/abs/2402.00559>) | Wikipedia. The dataset is gated on Hugging Face, listed as CC BY-ND 4.0 (<https://huggingface.co/datasets/google/reveal>) |
| ClaimVerify | pages cited by generative search engines (<https://arxiv.org/abs/2304.09848>) | possible |
| FactCheck-GPT | pages found by Google search (<https://arxiv.org/abs/2311.09000>) | possible |
| ExpertQA | Sphere (Common Crawl) and Google search results (<https://arxiv.org/abs/2309.07852>) | possible |
| LFQA | documents for ELI5 questions, including Bing results (<https://arxiv.org/abs/2310.12150>) | possible |
| RAGTruth | CNN/DailyMail, recent news, MS MARCO passages, Yelp (<https://arxiv.org/abs/2401.00396>) | possible through MS MARCO web passages |

A text search on 2026-12-13 of the HTML of the MiniCheck, WiCE, REVEAL, ClaimVerify, RAGTruth, LFQA, ExpertQA and FactCheck-GPT papers found neither "Gutenberg" nor "Wikinews". XSum's source is the BBC (<https://arxiv.org/abs/1808.08745>). The exclusion rule is in ADR 0026.

### Generator and teachers

| Model | Read at | Says |
| --- | --- | --- |
| Qwen3-8B | <https://huggingface.co/Qwen/Qwen3-8B> (card and `LICENSE`) | Apache-2.0 |
| Qwen3-14B | <https://huggingface.co/Qwen/Qwen3-14B> (card and `LICENSE`) | Apache-2.0 |
| Gemma 4 | <https://ai.google.dev/gemma/docs/gemma_4_license> | the page is the Apache License 2.0 |
| Decido-1 | <https://huggingface.co/decido-ai/decido-1-26b-a4b> (card, `LICENSE`, `NOTICE`) | Apache-2.0 weights and code; `NOTICE` lists ANLI (CC BY-NC 4.0); no term on outputs; `NOTICE` names Gemma-4-26B-A4B-it as base and Qwen3.8-27B for synthetic scenarios and 30% of soft targets |
| nimble-v4-max | <https://huggingface.co/bespokelabs/Nimble-v4-max> | weights released, CC BY-NC 4.0 ("may not be used for commercial purposes"), base Qwen3.8-27B (Apache-2.0); card last modified 2026-11-03 and describes version 4.1 |

### Where the judge vendors' API terms are (B11)

Located on 2026-12-13 for the owner's shortlist. The terms were not reviewed and carry no verdict. B11 uses verdicts at run time only, with no training on them. The three vendors are this session's pick, since the plan names no judge models.

- Anthropic: <https://www.anthropic.com/legal/commercial-terms> (effective 17 June 2025)
- OpenAI: <https://openai.com/policies/services-agreement/> (effective 1 January 2026) and <https://openai.com/policies/service-terms/>
- Google: <https://ai.google.dev/gemini-api/terms>, which redirects to <https://aistudio.google.com/docs/terms> (effective 23 March 2026)

