# Plan: beat the market on accuracy and speed (2026-12)

Status: proposed, 2026-12-13. Owner's goal, set on 2026-12-13: `lumen-verify` must surpass every grounding checker on the market on both accuracy and speed, and every gap that makes the product less likely to be adopted must close before the next release. Release PR #16 (0.2.0) is held until then.

This plan was written without running anything. The research behind it is in [`docs/research/2026-12-beat-the-market-sources.md`](../research/2026-12-beat-the-market-sources.md). The keep rules for every stage were written before any run, in [`docs/prereg/2026-12-13-beat-the-market.md`](../prereg/2026-12-13-beat-the-market.md). The architecture change is proposed in [ADR 0026](../adr/0026-tiered-verifier.md). Each stage runs in its own session, one at a time, and the orchestrator merges.

## Where Lumen stands

All Lumen figures below come from the test split, at most 1,000 claims per subset, seed 0, on 4-core GitHub runners ([claims 81 to 83](../claims-ledger.md#claim-81)).

| Checker | Average balanced accuracy | AUROC | p50 s | p95 s |
| --- | ---: | ---: | ---: | ---: |
| Lumen (M57 as shipped) | 65.4 | 0.739 | 0.19 | 1.70 |
| HHEM-2.1-Open | 71.9 | | 0.73 | 6.78 |
| MiniCheck-RoBERTa-L | 73.2 | 0.812 | 2.50 | 9.51 |
| MiniCheck-Flan-T5-L | 74.4 | | 2.76 | 18.29 |

The leaderboard (full test split, each entry with its own pipeline; read on 2026-12-13): GauntletScore and GauntletScore Sovereign 79.5, nimble-v4-max (27B) 79.5, Decido-1 Grounding 79.2, Decido-1 (26B, 4B active, Apache-2.0) 78.5, Bespoke-MiniCheck-7B (CC BY-NC) 77.4, Claude-3.5 Sonnet (retired) 77.2, FactCG-DeBERTa-L (0.4B) 75.6, MiniCheck-Flan-T5-L (0.8B) 75.0.

## What the evidence says is reachable

1. **Accuracy comes from training data, not architecture.** In MiniCheck's ablation, Flan-T5-L trained on ANLI alone scores 59.9 and with the 14K C2D and D2C examples added 74.7 (paper, Table 6; to be checked against the PDF). The same 35K recipe at 7B scores 77.4, so size adds about 2.4 points once the data is fixed. Lumen's default is trained on SNLI and MultiNLI only and scores 65.4, which fits that picture. The grounding programme's stage 8 tried to build such data with a commercial licence and stopped at the label gate (PR #42).
2. **The decision rule is not the limit.** Margins moved balanced accuracy but not AUROC (M57). The stage 5 combiner gained +1.9 points on dev and is not shippable (ADR 0020). On dev, scoring every sentence of the document instead of the closest three added 0.1 points. Atoms gave nothing beyond a separate cut (stage 3). False rejections dominate: on the four worst subsets, between 9% and 31% of supported claims are kept.
3. **The 79.5 tier needs 26B to 27B models or hosted frontier LLMs.** The sources stop there. Decido-1 needs about 30 GB of RAM and takes 4.1 s at p50 for five questions on an M4 Pro CPU. Its 8 GB and 4 GB variants lose 12 and 23 points on its own suite. GauntletScore needs hosted APIs or a 96 GB GPU, and its own sample shows a single frontier reader scoring 79.63 against the engine's 80.00. No published model under 1B parameters is above 75.6.
4. **The best checker that fits a 6 GB laptop is a 0.4B to 0.8B encoder or encoder-decoder at 75.0 to 75.6.** None of these can be shipped as they stand. FactCG's weights carry no licence on the card. MiniCheck-FT5 is trained on ANLI (CC BY-NC 4.0). Lumen must train its own from data whose terms allow commercial use.
5. **Speed has headroom only for a small model.** HHEM's p50 is 3.8 times Lumen's. A DeBERTa-v3-large pass costs roughly 14 times an xsmall pass in compute. That ratio is an estimate from layer and width counts, not a measurement; stage B1 measures it before anything is trained.

So the honest target is tiered, as ADR 0026 proposes:

- a **fast tier** that keeps Lumen at about 200 ms and passes HHEM;
- an **accurate tier** that matches the best checker a 6 GB laptop can run, while staying faster than every checker at that accuracy;
- a **cascade**, the default, that sends only the claims the fast tier is unsure of to the accurate tier.

Beating 79.5 on a 6 GB CPU is not supported by any evidence found, so the plan does not promise it from the local tiers. On 2026-12-13 the owner set the bar higher: beat GauntletScore, the best checker on the market at 79.5, on every axis. Two stages now aim at 79.6: B11, a judge for the cascade's hard claims, and B12, a GPU tier the project trains itself. Both are required. Each states its own hardware and cost.

## Targets

Every target is measured once, on the AggreFact test split, in the `aggrefact` workflow: at most 1,000 claims per subset, seed 0, paired with the M50 runs of HHEM and MiniCheck, on 4-core GitHub runners. Peak RAM is the peak resident set of the checker process during that run.

| Tier | Average balanced accuracy | p50 s | p95 s | Peak RAM | Beats |
| --- | ---: | ---: | ---: | ---: | --- |
| Fast (`standard` without the cascade) | ≥ 72.0 | ≤ 0.20 | ≤ 1.70 | ≤ 1.0 GB | HHEM-2.1-Open on both axes |
| Accurate (`accurate`) | ≥ 75.6 | ≤ 0.73 | ≤ 6.78 | ≤ 2.0 GB | every checker that fits 6 GB on accuracy; HHEM's speed, and so every checker at or above 72 |
| Cascade (proposed default) | ≥ 75.6 | ≤ 0.20 | ≤ 6.78 | ≤ 2.0 GB | the same, at the fast tier's p50 |
| Cascade plus judge (B11) | ≥ 79.6 on the full test split | ≤ 0.20 | stated | 2.0 GB local, plus the judge's API | GauntletScore on accuracy, p50 and cost per claim |
| Local GPU tier (B12) | ≥ 79.6 on the full test split | stated | stated | one 16 GB GPU | GauntletScore Sovereign on accuracy and hardware (it needs a 96 GB GPU) |

Each tier must also:

- keep the RAGTruth QA fit risk at or below 0.05, the owner's cap from M57;
- catch at least 101 of 106 swaps (`verify-speed`);
- keep human-label agreement at or above the shipped default's (`claims-human-adjudicated.jsonl`; 94 of 100 today).

The accurate threshold of 75.6 is FactCG-DeBERTa-L's leaderboard score, the best entry under 1B parameters. Lumen's test figures use 1,000-claim samples while the leaderboard uses the full split, so the release gate requires the lower end of the 95% interval of Lumen's own paired difference against MiniCheck-Flan-T5-L to be above zero, and the point estimate to be at least 75.6.

If B1 shows that no model reaching 75.6 can run at p50 ≤ 0.73 s, the accurate tier's speed target becomes "faster than MiniCheck-Flan-T5-L (p50 2.76 s, p95 18.29 s)". The owner decides whether that is enough before B4 is paid for.

## GauntletScore, axis by axis

GauntletScore leads the leaderboard: 79.51 for the hosted engine and 79.55 for Sovereign 1.0, on all 29,320 test claims (sources in the research notes). The owner's goal is to beat it on every axis below. Its authors published a verdict for every test claim, for both versions, so B10 compares Lumen with them claim by claim on the full split. The comparison is valid only if the claim ids and the dataset revision match the hash they publish.

| Axis | GauntletScore | Lumen today | Lumen target | Stage |
| --- | --- | --- | --- | --- |
| Accuracy, average of 11 | 79.51 hosted, 79.55 Sovereign | 65.4 (1,000-claim samples) | ≥ 79.6 on the full split, with the paired interval against both versions reported | B11, B12 |
| AggreFact-CNN, its strongest subset | 76.5 | 58.5 | ≥ 76.5 | B6, B11 |
| Speed | per claim not published; hosted runs 2 or 3 LLM readers per claim; Sovereign used 8.4 GPU-hours on a 96 GB GH200 for 29,320 claims, about 1.0 GPU-second per claim | p50 0.19 s on a 4-core CPU | p50 ≤ 0.20 s on CPU for the cascade with judge; below 1.0 GPU-second per claim for B12 on a 16 GB GPU | B8, B11, B12 |
| Hardware | hosted APIs, or a 96 GB GPU | 6 GB laptop, CPU | 6 GB laptop for every local tier; one 16 GB GPU for B12 | B1, B12 |
| Cost per claim | not published; hosted asks Reader C on about 80% of claims | free | judge cost stated per 1,000 claims, with fewer escalated claims than GauntletScore sends to its frontier reader | B8, B11 |
| Openness | engine, prompts, rules, model names and adapters closed | Apache-2.0, all code, rules and data recipes | unchanged | all |
| Reproducibility | verdicts and scorer only | every run reproducible from a workflow and a seed | unchanged | all |
| Licence clarity | not stated | ADR 0019 and ADR 0026 | every shipped model's data named with its terms | B0, B9 |

Lumen already wins on openness, reproducibility, licence clarity, hardware and p50. Accuracy is the gap, and only a large-model tier has evidence of reaching 79.6:

- GauntletScore's frontier reader alone scored 79.63 on a 2,992-claim sample.
- Bespoke's 7B model reaches 77.4 with MiniCheck's recipe.
- nimble-v4-max reaches 79.5 at 27B.

The cascade is what lets Lumen beat GauntletScore on cost and p50 too. Local models settle the easy claims, and only the hard ones go to a large model.

## The owner's five areas

The owner asked for work in five areas, while keeping about 200 ms. What the repository already shows, and where each goes in this plan:

| Area | Already measured | In this plan |
| --- | --- | --- |
| 1. Claim decomposition | Claims are split into sentences. Atoms gained nothing beyond a separate cut ([stage 3](../../benchmarks/results/aggrefact-2026-12-08-stage3-atoms.md)), and MiniCheck found the same (74.7 to 73.3). GauntletScore credits sentence-by-sentence reading for its CNN lead. | B6: the aggregation rule over a claim's sentences, re-fitted on the new model. Atoms are retried once, on the new model only. |
| 2. Evidence alignment | Scoring every sentence instead of the closest three added 0.1 points for xsmall. MiniCheck-RoBERTa-L scored 70.6 inside Lumen's premise selection (dev) and 73.2 on its own (test). | B5: premise selection against chunk-and-max for the new model. |
| 3. Hard-negative training | MiniCheck's synthetic data is worth up to 15 points. Stage 8 stopped at the label gate (PR #42): the generator build failed, the program build had 2 of 100 deletion negatives wrong, and a looser re-check had 6 of 200 wrong. | B2 measures what such data is worth at each size and how much label noise it tolerates. B3 builds it under a commercial licence. B4 trains on it. This is the main lever. |
| 4. Decision calibration | M57 margin, RAGTruth cap 0.05. The combiner gains +1.9 on dev and is not shippable (ADR 0020). AUROC did not move. | B7 re-fits the margin and the combiner for the new model. |
| 5. Error analysis | False rejections dominate. Per-subset kept and caught rates are in the M57 report. CNN AUROC is 0.524. | Every stage reports kept and caught rates per subset. B4 adds a dev error audit that steers a second data round. |

## Stages

Rules for every stage:

- Dev or fit splits only. The AggreFact test split is read once per final candidate, in B10.
- Every read is appended to its `reads.jsonl`. No dataset rows are committed.
- One Rust-building session at a time. The orchestrator schedules them, and the PR #43 session goes first if it is building.
- Kaggle work uses the owner's existing token and free T4s (about 30 GPU-hours a week).

### B0. Licences for data and teachers (desk, no compute)

- **Hypothesis.** Enough commercially usable training data and at least one usable teacher exist to train a 75-level checker.
- **Work.** Check, from the primary licence text:
  - candidate data: VitaminC, FEVER-NLI, WANLI, DocNLI, Wikipedia (CC BY-SA 4.0), Wikinews (CC BY 2.5), Project Gutenberg, US federal documents;
  - candidate generators and teachers: Qwen3 (Apache-2.0); Decido-1 (Apache-2.0 weights; its `NOTICE` lists ANLI, which is CC BY-NC); the Gemma 4 licence page; the nimble-v4-max licence, if its weights are released;
  - the sources Decido-1's `NOTICE` lists: VitaminC, WANLI (generated with GPT-3, so OpenAI's terms are checked too), Open-Jev and tasksource's commercial-use rows;
  - what MiniCheck's MIT label on GPT-4 text means in practice.
  Record each verdict in ADR 0026's data table in the form of ADR 0019.
- **Keep rule.** P-B0 in the pre-registration.
- **Compute, cost, blocker.** None.
- **Owner action.** Accept the data table, or strike sources from it. Lumen takes no legal position, as ADR 0019 says.

### B1. Latency ladder (free GitHub runner)

- **Hypothesis.** A DeBERTa-v3-base pass under INT8 ONNX fits a 0.73 s p50 per AggreFact claim with Lumen's premise selection. A large pass does not. Speed does not depend on the weights, so this needs no training.
- **Work.** Export INT8 ONNX for `deberta-v3-xsmall`, `-small`, `-base` and `-large`, and for `ModernBERT-base` and `-large`, with untrained classification heads, plus the shipped `nli-deberta-v3-xsmall` as a control. Run the `aggrefact` workflow's timing path on the dev split. Each size gets the same premises, so the time per claim is real. Record p50, p95 and peak RAM. Also try 1, 2 and 4 intra-op threads and batching chunks in fp32 against INT8. M54 found that INT8 scores move with padding.
- **Keep rule.** P-B1. This stage is a measurement that decides the tier sizes, so it has no pass or fail.
- **Compute, cost, blocker.** About 3 runner-hours, free. It uses the existing `lumen-lab backend-export` and `lumen@<ref>+<backend>` path from M57, which builds on the runner, so no local Rust build is needed.
- **Owner action.** None.

**B1 result** ([table](../../benchmarks/results/btm-b1-latency.md), run 49134558319, 1,100 dev claims, pooled percentiles). At 2 intra-op threads the fast tier size is `deberta-v3-small` (p50 0.187 s, p95 1.20 s) and the accurate tier sizes are `deberta-v3-xsmall`, `-small`, `-base` (p50 0.474 s, p95 3.58 s) and `ModernBERT-base`. At today's default of 1 thread the fast tier stays `xsmall`-sized (p50 0.200 s) and `base` misses the accurate bound by 8 ms, so later stages need 2 threads to use `small` and `base`. No large model meets the accurate bound (best: `deberta-v3-large`, 0.985 s). INT8 weights have to be signed, per channel, as in the shipped file: unsigned weights ran about 1.4 times slower. Batching was not measured.

### B2. Distil from the best open checker (Kaggle, research only, never shipped)

The owner asked on 2026-12-13 to learn from the checkers ranked above MiniCheck rather than from MiniCheck. Of the entries above 75.0, only Decido-1 (78.5, Apache-2.0 weights) can be run and so used as a teacher. The others cannot:

- GauntletScore: closed.
- Decido-1 Grounding: not public.
- nimble-v4-max: no released weights or licence found.
- Clef: no source found.
- Bespoke-MiniCheck-7B: CC BY-NC.
- Claude 3.5 Sonnet: retired.

Decido-1's `NOTICE` also lists its public training sources, most of them under commercial terms. Sources: `docs/research/2026-12-beat-the-market-sources.md`.

- **Hypothesis.** DeBERTa-v3 students trained on Decido-1's soft labels reach a higher dev score than the same students trained on gold labels from Decido-1's commercially licensed public sources, and the base size reaches at least 70.6 on dev (MiniCheck-RoBERTa-L in Lumen's harness). Flipping 3% of gold labels costs less than 0.5 points.
- **Work.**
  - **Teacher check, before any labelling.**
    - Run Decido-1 (the Q8_0 GGUF, 26.9 GB) on Kaggle: two T4s with llama.cpp layer split, or Kaggle's CPU RAM if the split does not fit.
    - Score 300 AggreFact dev claims, and check that it reproduces the published 78.5 within the sampling interval.
    - Time it. If a 4-bit build is needed to fit, its agreement with Q8_0 on those 300 claims is reported first.
  - **Claims to label.**
    - Stage 8's generated items (PR #42: 11,447 generator items and 13,815 program items from the Rust Book, the Rust Reference, rmcp and Wikinews), regenerated with stage 8's code if they are no longer on Kaggle.
    - Their failed labels are thrown away; Decido-1 relabels every item with a probability.
  - **Arm T (teacher):** students trained on SNLI, MultiNLI and the Decido-1-labelled items, with soft-label loss.
  - **Arm G (gold):** students trained on SNLI, MultiNLI and the commercially licensed sources Decido-1's `NOTICE` lists that fit grounding: VitaminC (CC BY-SA 3.0), WANLI (CC BY 4.0) and Open-Jev (CC0, its WANLI part CC BY 4.0). B0 confirms each one.
  - **Students:** small, base and large, two seeds each, evaluated through the `aggrefact` workflow's `+backend` path on dev.
  - **Noise tolerance for B3:** repeat arm G at base size with 3% and 6% of labels flipped.
  - **Storage:** checkpoints are kept in a private, unpublished store (a private Kaggle dataset or a private Hugging Face repository) that the workflow reads through a repository secret. None is published, released or shipped, and all are deleted after B4.
- **Keep rule.** P-B2. Its result picks the training recipe for B4 (arm T, arm G, or both mixed), the student sizes and the noise gate. If neither arm reaches 68.0 at base size, the fast tier's 72.0 target is withdrawn and the owner is told before B3.
- **Compute, cost, blocker.** About 25 to 35 T4-hours, free. Teacher labelling is the unknown; the teacher check times it before anything else is spent. Decido-1's own figure is 1.1 s for a 1k-token document with 5 questions on an M4 Pro GPU.
- **Owner action.** The owner's approval of B2 on 2026-12-13 was for MiniCheck's data. Its scope moved to Decido-1 at the owner's direction the same day; see the pre-registration addendum.
- **Licence decision for shipping.** Decido-1's `NOTICE` lists ANLI (CC BY-NC 4.0) among its training data. Students trained on its labels therefore raise the same question that kept MiniCheck-trained models out of the product. Arm T is a measurement only. On 2026-12-13 the owner decided that shipped models never learn from Decido-1's labels, for the same reason MiniCheck's models were excluded. If arm T beats arm G by a wide margin, that is read as a sign the clean data needs another round, not as a reason to ship the teacher's labels. ADR 0019 takes no legal position. Arm G is clean by construction.

**Result, 2026-12-15.** P-B2 picks a mix for research models (arm T minus arm G at base size +0.67, interval -0.86 to +2.17) and a 6% noise tolerance. Dev-B at base size: arm T 68.95, arm G 68.28, under the 70.6 hypothesis and over the 68.0 warning line. The large size is still to run. Details: `benchmarks/results/btm-b2-runs.md`.

### B3. Commercially clean grounding data, version 3 (Kaggle)

- **Hypothesis.** The C2D and D2C recipe, rebuilt on documents whose terms allow commercial use, with an Apache-2.0 generator and two-judge filtering, passes a label gate set from B2's measured tolerance.
- **Work.**
  - Documents: those B0 clears (Wikipedia, Wikinews, Rust docs, rmcp, US federal text), never the sources of the 11 AggreFact subsets.
  - Generator: Qwen3-8B, as in stage 8.
  - Hard-negative families:
    - MiniCheck's sentence removal, with the paraphrase check that failed in PR #42 (a remaining sentence restating the removed fact) replaced by a filter: two different Apache-2.0 judges must both find the fact unsupported;
    - number, date, entity and unit swaps;
    - negation;
    - quantifier and scope changes ("all" to "some", "always" to "usually");
    - cross-chunk claims (D2C);
    - claims that add one unstated detail to a supported fact. This is the commonest error in summaries.
  - Positives must be supported by both judges.
  - Target size: 20K to 40K items. MiniCheck used 14K.
- **Keep rule.** P-B3. Blind labels on 200 items, stratified by family and drawn after generation finishes, by the owner or a second person, not by the building session. Pass if the one-sided 95% Clopper-Pearson upper bound of the error rate is at or below the tolerance B2 measured. Without B2, the bound must be at or below 2%, stage 8's last rule. One redesign is allowed, with a fresh sample.
- **Compute, cost, blocker.** About 10 to 20 T4-hours for generation and judging, free. About 3 hours of human labelling.
- **Owner action.** Label 200 items blind, about 3 hours. This is the stage 8 human check, which has never been done.

**Result, 2026-12-15.** P-B3 passes after its one redesign: 4 wrong of 200, upper bound 4.52% against the 6% tolerance. 18,796 items, under the 20K target; the owner chose no top-up. Details: `benchmarks/results/btm-b3-data.md`.

### B4. Teacher and students (Kaggle)

- **Hypothesis.** A DeBERTa-v3-large teacher, trained with B2's winning recipe on B3 data plus SNLI and MultiNLI, reaches at least 74.0 on dev in Lumen's harness. Distilled with soft labels into the sizes B1 allows, it gives an accurate tier at ≥ 73.0 on dev and a fast tier at ≥ 69.5 on dev. Why these bars: in the same harness, test scores ran about 2.5 points above dev for both checkers measured both ways (HHEM 69.5 on dev and 71.9 on test, MiniCheck-RoBERTa-L 70.6 and 73.2). So the test targets of 75.6 and 72.0 need about 73.0 and 69.5 on dev. This is a heuristic from two checkers, not a guarantee; B10 decides.
- **Work.**
  - Train the teacher, binary head, 512 tokens. The teacher is trained on arm G's data and on B3's data, with gold labels only. Decido-1's labels are never used here.
  - Distil into the student sizes on the B3 data plus about 200K unlabelled claim and passage pairs drawn from cleared documents, with the teacher's soft labels.
  - INT8 ONNX export with a parity check, as in M49.
  - Dev error audit: kept and caught per subset, plus 100 sampled errors sorted by family. If one family dominates, one second data round targets it.
- **Keep rule.** P-B4.
- **Compute, cost, blocker.** About 20 to 30 T4-hours, free, over one to two weeks of quota.
- **Owner action.** None beyond the Kaggle token.

### B5. Evidence alignment for the new model (free GitHub runner)

**Before any B5 to B8 figure is trusted** (added 2026-12-14): the harnesses from PR #48 (merged as 52cdad2) and PR #49 have not yet run on a real `lumen verify` report. Batch 3 starts with two checks, and stops to fix any failure before measuring anything:

1. `ragtruth_risk.py` reproduces `main`'s recorded release risk under the 5% cap (margin 0.35), using the original measurement's reads. This needs no new split read.
2. The Python evidence selection in `premises.py` matches Rust's on the same inputs.

The run commands are in `b5-b7-b11-handover.md` in the shared session notes.

- **Hypothesis.** For the trained models, chunk-and-max over the whole document beats Lumen's closest-premise selection by at least 0.5 points on dev, at a cost B1 can price.
- **Work.**
  - Variants: closest 3 (today); closest 3 plus the gated whole-document fallback (M57); chunk-and-max at about 400 tokens with sentence-boundary cuts (MiniCheck); embedder-ranked premises.
  - Each variant gets the swaps run, because M57's ungated chunks let a swap pass.
- **Keep rule.** P-B5.
- **Compute, cost, blocker.** About 6 runner-hours, free.
- **Owner action.** None.

### B6. Claim sentences and decomposition (free GitHub runner)

- **Hypothesis.** With a better sentence model, a softer rule over a claim's sentences recovers CNN (claim 83: AUROC 0.524, 276 of 558 claims have more than one sentence). Candidate rules: the minimum with a margin, the second-lowest sentence, or a mean below a threshold. The rule is fitted on dev-A and measured on dev-B.
- **Work.** Replay offline from recorded sentence scores, as `ablation.py` already does. Retry atoms once, with the stage 3 code on the new model.
- **Keep rule.** P-B6.
- **Compute, cost, blocker.** About 2 runner-hours, free.
- **Owner action.** None.

### B7. Calibration and the combiner (free GitHub runner)

- **Hypothesis.** Re-fitting the margin for each tier under the 0.05 RAGTruth risk cap, and then the stage 5 combiner with a request-local `novel_mass` (ADR 0020, steps 1 to 3), adds at least 0.5 points on dev to the B4 and B5 tiers.
- **Work.**
  - Margin grid on dev, under the M57 rule.
  - Combiner refit with leave-one-subset-out.
  - A Rust port only if the harness passes. RAGTruth fit read, logged.
- **Keep rule.** P-B7.
- **Compute, cost, blocker.** About 4 runner-hours, free. A Rust build if ported.
- **Owner action.** None.

### B8. Speed and the cascade (free GitHub runner, Rust build)

- **Hypothesis.** A band on the fast tier's score, fitted on dev, sends at most 40% of claims to the accurate tier and keeps at least 98% of the accurate tier's dev gain. Because fewer than half the claims escalate, the cascade's p50 stays the fast tier's.
- **Work.**
  - Band fitted on dev-A, measured on dev-B.
  - Thread and batch settings from B1.
  - Keep the model loaded across calls in the Python sidecar. The M57 gap analysis, item 5, has not been measured.
  - `verify-speed` run against `main`.
- **Keep rule.** P-B8.
- **Compute, cost, blocker.** About 4 runner-hours, free. Rust build.
- **Owner action.** None.

### B13. Answer repair (free GitHub runner, Rust build; runs after B8, before B9)

Added by the owner on 2026-12-14. Today Lumen returns a verdict; with repair it also fixes the answer. Repair reuses the verifier, retrieval and the proxy, and adds no new model.

- **Hypothesis.** Dropping the unsupported sentences removes most hallucinated content and keeps most of the supported content, at almost no cost in latency. When the policy allows an LLM, rewriting one sentence at a time and checking it again does better than dropping.
- **Work.**
  - Three modes, set per collection and per proxy route:
    - `drop`: the default, with no LLM. Unsupported sentences are removed, and one closing line names what the sources do not cover. Cited, supported sentences are kept unchanged.
    - `retrieve`: the unsupported claim is used as a new query, and the claim is checked again against the new evidence.
    - `rewrite`: only where the remote or local LLM policy allows. The LLM rewrites only the unsupported sentence from the evidence, and the rewrite is checked again. If it still fails, the sentence is dropped.
  - At most one repair round. Every original verdict, repair step and re-check goes into the trace and the Observatory.
  - A repaired answer is never released unchecked.
  - Exposed in `lumen ask`, the proxy (`X-Lumen-Repair` header or route setting), `/verify` and `lumen_verify.check(..., repair=...)`.
- **Keep rule.** P-B13.
- **Compute, cost, blocker.** About 3 runner-hours, free. Rust build. `rewrite` is measured with the B11 judge on 200 items if B11 has run; otherwise it ships switched off.
- **Owner action.** None.

### B9. Ship the tiers (Rust session, then PyPI)

- **Work.**
  - Pin the models in `lumen pull`, with hashes.
  - Model cards on Hugging Face under the project's account, with the licence record from B0 and ADR 0019's attribution for SNLI and MultiNLI (CC BY-SA).
  - Presets: `standard` becomes the cascade; `fast` and `accurate` are added; `high` and `exact` stay.
  - `swaps`, `verify-speed` and the human-label check on every preset.
  - Book and README sections, written with only dev figures until B10.
- **Keep rule.** P-B9: the release checks pass, with no new test read.
- **Owner action.** Create the Hugging Face model repositories, or approve publishing under an existing account.

### B10. Final test reads (free GitHub runner)

- **Work.**
  - One `aggrefact` test read per tier (fast, accurate, cascade), seed 0, paired with the M50 runs of HHEM and MiniCheck. Each read is logged.
  - The same runs time HHEM-2.1-Open and both MiniCheck models again on the same runner type, so the speed comparison is paired. Decido-1 cannot be timed on a 16 GB runner; its published figure is cited, not compared.
  - Claims ledger rows, README table, book page, `check-claims` and `check-readme`.
- **Keep rule.** P-B10: each tier's target, as stated under Targets. A tier that misses ships only with its missed targets stated, and only if the owner says so (see the release gate).
- **Owner action.** None to run. The owner decides on the release.

### B11. Judge for the cascade's hard claims (paid API, required)

- **Hypothesis.** Sending the cascade's abstain band to a current frontier LLM judge lifts the average to at least 79.6 on the full test split. The local tiers keep the p50 at or below 0.20 s, and fewer claims reach a large model than GauntletScore sends to its frontier reader (about 80%).
- **Work.**
  - Stage 7's `cascade.py`, already built (open item G4).
  - Pick the judge on dev-A among two or three current frontier models. Use one prompt per model, fixed before the run, built from Decido-1's published grounding prompt, plus a sentence-by-sentence read for multi-sentence claims (GauntletScore's CNN mechanism).
  - Measure on dev-B. One full-split test read follows only if dev passes.
  - Report the cost per 1,000 claims and the share of claims escalated.
- **Keep rule.** P-B11.
- **Compute, cost, blocker.** Paid API calls. As an estimate, about 40% of 29,320 claims escalated at about 1,500 tokens each is roughly 18M input tokens for the test read. The dev runs add about a third. At current mid-tier frontier prices that is tens of dollars, not hundreds. The B8 band fixes the real count.
- **Owner action.** Add the `JUDGE_API_KEY` repository secret, approve the shortlist of judge models, and set a spending cap.

### B12. A GPU tier the project trains itself (Kaggle, required)

- **Hypothesis.** An Apache-2.0 open model, Qwen3-8B or Qwen3-14B as B0 clears, fine-tuned with QLoRA on arm G and B3 data, reaches ≥ 79.6 self-hosted on one 16 GB GPU. That would beat GauntletScore Sovereign, which needs 96 GB, with no data the project cannot ship. The evidence is thin: Bespoke's 7B model reaches 77.4 and nimble-v4-max reaches 79.5 at 27B, so 79.6 at 14B or below is unproven.
- **Work.**
  - QLoRA fine-tunes on Kaggle T4s with a binary label head read from next-token probabilities, as Decido-1 does. 4,096-token documents.
  - Score dev-B on a Kaggle T4.
  - Use it as the cascade's escalation target, in place of the judge, for users with a GPU.
  - Measure latency and memory on the T4.
  - One full-split test read follows only if dev passes.
- **Keep rule.** P-B12.
- **Compute, cost, blocker.** About 30 to 50 T4-hours, free, over two to three weeks of quota; this is an estimate. It starts after B4, because it trains on the same data.
- **Owner action.** None beyond the Kaggle token.

## How the stages are run

Set by the owner on 2026-12-13. Each session takes a batch of consecutive stages, not just one. The orchestrator holds the plan's state, checks each batch's result, merges it into `docs/beat-the-market-plan`, and starts the next batch in a fresh session with a short brief.

| Batch | Stages | Runs on | Pauses for the owner |
| --- | --- | --- | --- |
| 1 | B0, B1 | desk, GitHub runners | none |
| 2 | B2, B3, B4 | Kaggle | B3's 200 blind labels |
| 3 | B5, B6, B7 | GitHub runners | none |
| 4 | B8, B13, B9 | GitHub runners, one Rust build at a time | Hugging Face repositories |
| 5 | B12 | Kaggle, after batch 2 | none |
| 6 | B11, B10 | paid API, GitHub runners | billing with a spending cap for the judge key |

When something fails, it is fixed at once, in the same session:

- **Code, workflow or infrastructure faults** are fixed immediately and the run is repeated. These are not keep-rule failures.
- **A missed keep rule** uses the stage's pre-registered redesign straight away, in the same session. A keep rule is never loosened to make a run pass.
- **The session stops and reports only** when the redesign also fails, or when the owner must decide something.

The orchestrator starts each next batch as soon as the previous one has been checked and merged, without waiting for the owner. The batch pauses listed in the table are the exceptions.

### Ready before Kaggle finishes

Set by the owner on 2026-12-14. Training stays on the free Kaggle quota: no paid GPU and no second Kaggle accounts. Everything that does not need the new models is finished and verified while Kaggle trains. When the last model lands, the remaining work is swapping it in, measuring it and releasing. These tracks run one session at a time, each ending in a PR against `main` with green CI:

| Track | Work | Ends when |
| --- | --- | --- |
| R1 | Batch 3 pre-checks: RAGTruth risk reproduction, Python and Rust premise parity, the 4-core `premises.py` workflow | each B5 to B7 harness is shown trustworthy on today's model |
| R2 | App health review across Rust, the Python SDK and lab, and the web UI: bugs, dead code, unused or half-finished functions | every bug has a regression test that fails before the fix and passes after, runs in CI, and same-kind bugs elsewhere are fixed too; nothing unused is left without a reason |
| R2+ | Repeat review passes. After R2 merges, a fresh session re-reviews the whole app without R2's findings in view, looking for what R2 missed, and fixes it the same way. Passes repeat until one finds no new bug of real impact (crash, wrong result, data loss, security, wrong docs). Each pass uses different lenses: fuzzing CLI and API inputs, concurrency, offline and huge inputs, upgrade from 0.1.x data, Windows, macOS and Linux paths | a full pass finds nothing new; every bug found in any pass has a regression test that fails before the fix and runs in CI |
| R3 | Model drop-in rehearsal and tier plumbing (A3, B8 and B9 mechanics): export, INT8 quantisation, packaging, hash-checked download per tier, `fast`, `accurate` and cascade presets in `check()`, the CLI and `/verify`, cascade escalation in Rust, run end to end with today's model as a stand-in | swapping a new model in is one documented command, with tests |
| R4 | B13 answer repair code: `drop`, `retrieve`, `rewrite`, exposed in `lumen ask`, the proxy, `/verify` and `check(..., repair=...)` | the modes work and are traced; P-B13 is measured only with the final model |
| R5 | B11 judge in the product, with a mocked judge, plus the B10 final-read workflow, ready to run without reading test | the judge path and the B10 workflow pass dry runs |
| R6 | Understandable product: README and book quick start for the tiers, an A9 comparison page whose numbers fill from the ledger, model card templates, draft release notes | a new user can install, choose a tier and read the trade-offs without help |
| R6b | Data fields for the future dataset (A20, A21): every trace and certify review stores claim, evidence span, verdict, scores, model and backend version, labeller id, label type (human or model), review mode (blind or not) and a consent flag, defaulting to "not shared"; schema migration with tests | traces and reviews written today can feed A20 and A21 later without a backfill |
| R7 | End-to-end verification of everything above on a clean install | one recorded pass, failures fixed |

No stalls (owner, 2026-12-14):

- A Kaggle job queued more than 45 minutes, or any failed job, is reported at once with its cause. Nothing waits silently.
- Reversible fixes come first: re-push under a new slug before any deletion. A permanent deletion needs the owner's yes in the session that does it.
- At most two Kaggle jobs are submitted at a time, and the remaining GPU hours and Kaggle's status are checked before each push.
- Tracks that need no local build, such as static review, Python, web and docs, run beside a session that holds the machine, so the queue never idles. Local Rust builds and `lumen verify` runs stay one at a time.
- A finished PR is merged into `main` at once by the orchestrator: the session reports it done, CI is green, and the diff and results are checked. Then its branch is deleted and the next track starts. Release PR #16 is the only exception.
- Closing the desktop app stops sessions and their local jobs. After a restart the orchestrator checks every session and resumes each stopped job from its last finished output.

Owner items that also do not wait on Kaggle: A7 (keep or rename), the Hugging Face repositories for B9, and the judge's spending cap for B11.

## Owner actions in order

1. B0: accept or strike rows of the data table.
2. B2: research-only distillation from Decido-1. The approval of 2026-12-13 was given for MiniCheck's data, and its scope moved to Decido-1 at the owner's direction.
3. Decided on 2026-12-13: shipped models never learn from Decido-1's labels, because ANLI is in its training data. Decido-1 stays a research yardstick in B2. Optional: write to Decido (founders@getdecido.ai) asking for a build without ANLI or a written position on using its outputs as training labels. A clear yes from them would be the only reason to reopen this.
4. B3: label 200 items blind (about 3 hours). A second labeller makes this stronger.
5. B9: Hugging Face repositories for the models.
6. Release: approve 0.2.0 against the gate below.
7. B11: the `JUDGE_API_KEY` secret was added on 2026-12-13, holding a Google Gemini key, so the shortlist starts with Gemini models (`kind: gemini`). Still open: approving the shortlist and setting a spending cap in Google's console.

Not needed: a paid GPU. The plan fits the free Kaggle quota if B3 and B4 use under 60 T4-hours. If they need more, the owner is asked before any paid compute.

## Adoption gaps

| # | Gap | Fix | Owner | Blocks release |
| --- | --- | --- | --- | --- |
| A1 | Accuracy: Lumen is last of four on all eleven subsets | Stages B0 to B10 | sessions; owner actions above | yes |
| A2 | The pytest plugin and the LangChain, LlamaIndex, Haystack, Ragas and DeepEval adapters are on `main` only, not on PyPI | ship them in the 0.2.0 wheel; CI installs each extra from the built wheel | session | yes |
| A3 | No way to choose speed or accuracy per call | `fast`, `accurate` and cascade presets (B9), one argument in `check()` | session | yes |
| A4 | The model download is a separate step (`pull`) | download on first `check()`, with hash check, progress on stderr and an offline flag; `pull` stays for air-gapped installs | session | yes |
| A5 | Python ≥ 3.11 only | support 3.9 and 3.10; the wrapper is pure Python | session | yes |
| A6 | Wheels only for Linux x86_64, macOS arm64 and Windows x86_64 | add Linux aarch64 (Graviton, Docker on Apple silicon) and musl | session | yes for aarch64, no for musl |
| A7 | Name collision (`lumen` on PyPI, crates.io and GitHub) | owner decides keep or rename (`docs/launch/rename.md` recommends `groundspan`); rename before the launch posts | owner | no, but blocks the launch posts |
| A8 | No hosted demo | Hugging Face Space (`docs/launch/hf-space.md`), CPU basic tier, fast tier | owner account, session builds | no, blocks the launch posts |
| A9 | No comparison page | a book page with the B10 head-to-head, the leaderboard context and where Lumen loses (ExpertQA, the 79.5 tier) | session | yes |
| A10 | Long-document latency: p95 1.70 s today, and the accurate tier will be slower | B5 and B8, with the p95 stated per tier and a document-length table in the book | sessions | no, stated |
| A11 | English only | after release: a multilingual tier (mDeBERTa-v3-base) only if B0 clears multilingual NLI data; until then the Limits section says English only | later | no |
| A12 | No GPU path | ONNX Runtime CUDA and DirectML providers behind a feature flag, measured once | later | no |
| A13 | API server | `lumen serve` exists; add a documented `/verify` page with an OpenAPI schema and a Docker one-liner | session | no |
| A14 | No JavaScript or TypeScript client | a thin client over `/verify` | later | no |
| A15 | No visibility on the leaderboard | after B10, submit the full-split scores of each tier to the leaderboard maintainers | owner sends, session prepares | no |
| A16 | Demo video and the MCP daily-use log are still open (`docs/HUMAN-TASKS.md`) | as listed there | owner | no |
| A17 | The licence story is not told: few checkers ship commercially clean data | a short "Why these models" section citing ADR 0019 and ADR 0026 | session | no |
| A18 | API keys with roles only (ADR 0018): no user accounts, single sign-on or access audit log | after release: OIDC sign-in, per-user roles, an append-only access log; the paid tier for teams of more than 10 builds on it | later | no |
| A19 | The reliability figures exist (false-supported rate, abstention, coverage, p50/p95) but there is no single view per deployment | after release: one Observatory page per deployment showing them over time, from the traces and `lumen-certify`'s monitor | later | no |
| A20 | No path from real disputed claims to better models | after release, a local loop per deployment. Users confirm or dispute verdicts in the Ask and Trace screens; disputed claims go to blind human review as in B3; the deployment refits its calibration, and later a small adapter, on its own human labels only. A new local model ships only if it beats the current one on a held-out human set from that deployment. Model verdicts are never used as labels, and data never leaves the deployment | later | no |
| A21 | No shared dataset of real, human-judged claims, which would be the strongest moat | after release: strictly opt-in contribution. A deployment can share redacted, human-labelled claims (supported, unsupported, contradicted, with evidence spans) under a written data licence and consent recorded per claim. Every shared claim keeps its source, labeller, label type and consent. Contributions are deduplicated against every evaluation set, screened for poisoned or low-agreement labels, and used to train shipped models only after a licence review in an ADR. Without consent nothing is shared, and the README states this plainly | later | no |

## Release gate

0.2.0, or any later release, ships when all of these hold:

1. **Accuracy and speed.** In B10, the cascade, the default, meets its accuracy, p50, p95 and RAM targets, and the accurate tier meets its own. A tier that misses is either removed or shipped with the miss stated in the README and the ledger. The owner chooses which, in writing in the release PR.
2. **Safety floors.** Each shipped preset keeps the RAGTruth fit risk at or below 0.05, catches at least 101 of 106 swaps, and matches or beats today's human-label agreement.
3. **Evidence.** Every number in the README, the book and the launch drafts has a ledger row. `check-claims` and `check-readme` pass. Each B10 read appears once in `benchmarks/aggrefact/reads.jsonl`.
4. **Licences.** ADR 0026 is accepted, its data table is complete, and every shipped model's card names its data and their terms.
5. **Adoption blockers.** A2 to A5, A9, and the aarch64 half of A6 are closed.
6. **GauntletScore.** One tier, B11 or B12, reaches ≥ 79.6 on the full test split, with the paired comparison against GauntletScore's published per-claim verdicts reported. If both B11 and B12 fail their dev rules, the orchestrator stops and asks the owner whether to release the local tiers with GauntletScore's lead stated, or to keep holding.
7. **Release PR.** #16 is rebased, its notes are rewritten from B10's figures, and the owner approves it.

If B2 or B4 shows that the accuracy targets cannot be reached on a 6 GB CPU, the orchestrator stops and asks the owner whether to release with the measured figures, stated as misses, or to keep holding. The plan does not lower a target after seeing a result.

## What this plan does not do

- It does not retry what failed for reasons that still apply: the date and entity guards (stage 4), atoms on the xsmall model (stage 3), or unsupported-side abstention (stage 6).
- It does not use ANLI, MiniCheck, FactCG or Bespoke weights or data in anything shipped. Decido-1's labels never reach a shipped model (owner decision, 2026-12-13).
- It does not run a local LLM on the 5.8 GB development machine. Generation and training run on Kaggle.
