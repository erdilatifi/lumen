# 0026: A tiered verifier with Lumen-trained models

Status: proposed, 2026-12-13. The owner decides.

## Context

The owner wants `lumen-verify` to beat every checker on the market on both accuracy and speed. Lumen's verifier scores 65.4 average balanced accuracy at 0.19 s p50 (claims 81 and 82). The best checkers that fit a 6 GB laptop score 75.0 to 75.6 (MiniCheck-Flan-T5-L and FactCG-DeBERTa-L, leaderboard read on 2026-12-13). The top entries, around 79.5, are 26B to 27B models or pipelines of hosted LLMs. Sources and figures: `docs/research/2026-12-beat-the-market-sources.md`.

No published model reaches both 75 and 0.2 s on a CPU. MiniCheck's ablation shows that the accuracy comes from synthetic grounding data. Lumen cannot ship that data, or the models trained on it: ANLI is CC BY-NC 4.0, and the synthetic text is GPT-4 output.

## Decision

1. The verifier gets three presets over two Lumen-trained models:
   - `fast`: a small model at Lumen's current speed;
   - `accurate`: a larger model, base size or whatever stage B1 allows;
   - `standard`: the default, a cascade that sends the fast model's uncertain band to the accurate model.

   `high` and `exact` keep their meaning.
2. Both models are trained by the project, on data whose terms allow commercial use and are disclosed. The data is generated with an Apache-2.0 model and filtered by two judges. A large teacher is distilled into both. Each model's card names its data and their terms, in the form of ADR 0019.
3. Each preset's accuracy and speed are stated separately, from its own test read. The cascade's figures never borrow the accurate tier's accuracy or the fast tier's p95.
4. An LLM judge tier stays optional and hosted. Its figures always carry their cost and their dependency.

## Data table

Filled in by stage B0. Columns: source, use, licence, where the terms were read and on what date, verdict.

| Source | Use | Licence | Read | Verdict |
| --- | --- | --- | --- | --- |
| SNLI, MultiNLI | base NLI | CC BY-SA 4.0; OANC | ADR 0019 | usable, with attribution and share-alike |
| ANLI | none | CC BY-NC 4.0 | facebook/anli card, 2026-12-13 | excluded |
| MiniCheck C2D and D2C | not used | MIT on the card; GPT-4 output from news and web text | dataset card, 2026-12-13 | not for shipped models |
| [VitaminC](https://huggingface.co/datasets/tals/vitaminc) | gold data, arm G | CC BY-SA 3.0 on the authors' card (the code repository is MIT); attribution and share-alike | card and repository, 2026-12-13 | usable |
| [WANLI](https://huggingface.co/datasets/alisawuffles/WANLI) | gold data, arm G | CC BY 4.0 on the authors' card; attribution. Text generated with GPT-3 Curie on 3 to 5 November 2021 ([paper](https://arxiv.org/abs/2201.05955)) | card and paper, 2026-12-13; third-party terms tracker, 2026-12-13 | excluded (owner, 2026-12-13). OpenAI's own text from that time has not been read. A third-party tracker ([Starling Publishing, "Terms watch"](https://starlingpublishingllc.com/frontier-playbook/terms), last checked 2026-11-21, partly read through a summary) cites OpenAI's API Terms of Use of 6 August 2021 as barring use of "the APIs to develop competing products or services". The explicit ban on using output to train competing models appears only from 2023 |
| [Open-Jev](https://huggingface.co/datasets/ZefanCai/Open-Jev) | gold data, arm G | CC0-1.0 for generated records; MIT for code | card and notices, 2026-12-13 | usable, without the `customer-control` records (they carry third-party question text with no verified licence) |
| [Open-Jev-v1.1](https://huggingface.co/datasets/ZefanCai/Open-Jev-v1.1) | gold data, arm G | CC0-1.0 generated records; WANLI part CC BY 4.0 | `LICENSE-DATA.md` and notices, 2026-12-13 | usable, same exclusion; its WANLI rows duplicate WANLI's and follow WANLI's verdict |
| [tasksource-jev-typed-decisions](https://huggingface.co/datasets/tasksource/tasksource-jev-typed-decisions), `license_use=commercial` rows | none | mixed per source; the card calls `license_use` a best-effort classification, not legal clearance | card and `sources.yaml`, 2026-12-13 | excluded: the commercial rows include RAGTruth and WiCE (AggreFact subsets) and DocNLI (contains ANLI) |
| [tasksource procedural-typed-decisions](https://huggingface.co/datasets/tasksource/procedural-typed-decisions) | none | Apache-2.0, procedurally generated | card, 2026-12-13 | usable, not grounding data |
| [FEVER](https://fever.ai/download/fever/license.html) | optional, not in arm G | Wikipedia article terms, else CC BY-SA 3.0; attribution and share-alike | licence file, 2026-12-13 | usable |
| [FEVER-NLI](https://github.com/easonnie/combine-FEVER-NSMN/blob/master/other_resources/nli_fever.md) (packaged file) | none | no licence statement names the file; the repository that describes it is MIT | description, repository licence and a Hugging Face copy's card, 2026-12-13 | not usable as packaged; rebuild from FEVER if wanted |
| [DocNLI](https://github.com/salesforce/DocNLI) | none | BSD-3-Clause on the repository; data built from ANLI, SQuAD, DUC2001, CNN/DailyMail and Curation ([paper](https://arxiv.org/abs/2106.09449)) | licence and paper, 2026-12-13 | excluded: contains ANLI and an AggreFact source |
| [Wikipedia](https://en.wikipedia.org/wiki/Wikipedia:Copyrights) | B3 documents | CC BY-SA 4.0 (and GFDL); attribution and share-alike | policy page, 2026-12-13 | usable, with the exclusions below |
| [Wikinews](https://en.wikinews.org/wiki/Wikinews:Copyright) | B3 documents | CC BY 2.5 (September 2005 to 15 December 2024), CC BY 4.0 after, public domain before; attribution | policy page, 2026-12-13 | usable, with the exclusions below |
| [Project Gutenberg](https://www.gutenberg.org/policy/license.html) | B3 documents | book text unrestricted by US copyright; the trademark licence applies unless every Project Gutenberg reference is removed | licence and terms of use, 2026-12-13 | usable for public-domain books with the header, licence and name removed; check law outside the US |
| [US federal works](https://www.law.cornell.edu/uscode/text/17/105) | B3 documents | no US copyright (17 USC 105); not contractor or third-party content, not state or local works ([USAGov](https://www.usa.gov/government-copyright)) | statute and page, 2026-12-13 | usable |
| [Qwen3-8B](https://huggingface.co/Qwen/Qwen3-8B/blob/main/LICENSE) | generator, judge, B12 base model | Apache-2.0; no term on outputs; keep the licence and notices when distributing a fine-tune | licence and card, 2026-12-13 | usable |
| [Qwen3-14B](https://huggingface.co/Qwen/Qwen3-14B/blob/main/LICENSE) | B12 base model | Apache-2.0; same duties | licence and card, 2026-12-13 | usable |
| [Gemma 4](https://ai.google.dev/gemma/docs/gemma_4_license) | judge | Apache-2.0; no term on outputs | licence page, 2026-12-13 | usable |
| Decido-1 (`decido-ai/decido-1-26b-a4b`) | research yardstick in B2 only | Apache-2.0 [weights](https://huggingface.co/decido-ai/decido-1-26b-a4b); its `NOTICE` lists ANLI (CC BY-NC 4.0) among its training data | licence, `NOTICE` and card, 2026-12-13 | excluded from shipped models (owner, 2026-12-13) |
| [nimble-v4-max](https://huggingface.co/bespokelabs/Nimble-v4-max) | none | weights released under CC BY-NC 4.0 | model card, 2026-12-13 | excluded |
| Anthropic API | B11 judge candidate, run time only | [Commercial Terms of Service](https://www.anthropic.com/legal/commercial-terms), effective 17 June 2025 | page located 2026-12-13; terms not reviewed | no verdict; for the owner's shortlist |
| OpenAI API | B11 judge candidate, run time only | [Services Agreement](https://openai.com/policies/services-agreement/), effective 1 January 2026, and [Service terms](https://openai.com/policies/service-terms/) | pages located 2026-12-13; terms not reviewed | no verdict; for the owner's shortlist |
| Google Gemini API | B11 judge candidate, run time only | [Gemini API Additional Terms of Service](https://ai.google.dev/gemini-api/terms), effective 23 March 2026 | page located 2026-12-13; terms not reviewed | no verdict; for the owner's shortlist |

### B0 result (2026-12-13)

**Arm G** is SNLI, MultiNLI, VitaminC, WANLI and Open-Jev. FEVER-NLI, DocNLI and the tasksource commercial rows are not in it. If the owner strikes WANLI, arm G is SNLI, MultiNLI, VitaminC and Open-Jev without its WANLI rows. NLI pairs rebuilt from FEVER could be added, which the pre-registration would need to record first.

**AggreFact overlap.** The cleared document sources are not clear of AggreFact. WiCE's claims are Wikipedia sentences, REVEAL's documents are Wikipedia paragraphs, and ClaimVerify, FactCheck-GPT, ExpertQA, LFQA and WiCE use web pages that can include any of these sites. MeetingBank is city council records, so no municipal record is used. B3 must therefore exclude:

1. every Wikipedia article whose title appears as `claim_title` in WiCE's train, dev or test files;
2. every candidate document, from any source, that shares a sequence of 8 words (lowercased, punctuation removed) with any AggreFact dev or test document or claim. The whole article or book is dropped, not the passage.

The second step reads AggreFact test text, not labels; each run of it is logged in `reads.jsonl`. It also covers REVEAL, whose release is gated and was not read.

**P-B0 passes.** English Wikipedia had 7,277,114 articles and English Wikinews 22,237 on 2026-12-13 ([Wikipedia statistics](https://en.wikipedia.org/wiki/Special:Statistics), [Wikinews statistics](https://en.wikinews.org/wiki/Special:Statistics)). At one item per document, 20,000 items need under 0.3% of Wikipedia alone, so the exclusions cannot plausibly bring supply under the bar. This is a count of supply only: the filter has not been run, and label quality is P-B3's question.

## Consequences

- Two models to pin, export, check for parity and keep in step.
- The cascade's p95 is the accurate tier's.
- Training runs on Kaggle, and every model's data is auditable.
- If the accurate tier misses 75.6, the presets still ship with their measured figures, stated as missed, only if the owner says so (release gate in the plan).
