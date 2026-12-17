# Self-learning engine: design (2026-12)

Status: proposed. Scope: plan items A20 (local loop), A21 (opt-in shared dataset) and R6b (data fields) from `docs/plans/2026-12-beat-the-market.md`. This document is a design and research record. It ships no code. Every quantitative claim below either cites a source (numbered, listed in [References](#references)) or is named as a planned measurement (marked **PM-n**, listed in [Planned measurements](#planned-measurements)).

## Contents

1. [Summary](#1-summary)
2. [What exists today](#2-what-exists-today)
3. [Research: what transfers to a local-first CPU product](#3-research-what-transfers-to-a-local-first-cpu-product)
4. [Signals and the R6b schema](#4-signals-and-the-r6b-schema)
5. [Label quality: from noisy users to trusted labels](#5-label-quality-from-noisy-users-to-trusted-labels)
6. [What learns, and how](#6-what-learns-and-how)
7. [Shipping a learned change: gates, shadow, rollback](#7-shipping-a-learned-change-gates-shadow-rollback)
8. [Safety: regression, poisoning, privacy](#8-safety-regression-poisoning-privacy)
9. [Shared learning (A21)](#9-shared-learning-a21)
10. [Measurement: the learn-sim benchmark](#10-measurement-the-learn-sim-benchmark)
11. [Phases and implementation tracks](#11-phases-and-implementation-tracks)
12. [Open-source strategy: where the moat is](#12-open-source-strategy-where-the-moat-is)
13. [Owner decisions](#13-owner-decisions)
14. [Planned measurements](#planned-measurements)
15. [References](#references)

---

## 1. Summary

The engine makes `lumen-verify` and retrieval improve with use, without ever trusting a label it cannot audit and without ever shipping a change it cannot prove is no worse.

```
 capture ──► nominate ──► blind review ──► label model ──► learners ──► gates ──► shadow ──► champion
 (R6b)      (active +      (planted         (Dawid-Skene    (calibration,  (floors    (live,      (e-process
             audit          controls,        anchored on     thresholds,    ratchet,   not shown)  monitor,
             sampling)      no verdict       controls)       reranker,      holdout)               auto
                            shown)                           adapter)                              rollback)
```

Six choices carry the design:

1. **Two label streams.** A small *audit* stream is sampled uniformly at random with a recorded inclusion probability. It alone feeds calibration, risk estimates, gates and measurement, so they stay unbiased. A larger *active* stream is chosen for informativeness (uncertainty, tier disagreement, user disputes) and feeds training only. This split is what makes active learning and valid statistics compatible [Zrnic and Candès, 2024, ref 6].
2. **Only blind human labels are labels.** An inline "dispute" or "confirm" in the Ask or Trace screen is a *nomination*: it queues the claim for blind review, where the reviewer sees the claim and evidence but not the model's verdict or score (as in B3 and `lumen certify`). Model verdicts and implicit signals are never labels (A20's rule).
3. **Labeller reliability is measured, not assumed.** Blind queues carry planted controls (reuse of `lumen-certify` controls), each labeller gets a Beta posterior over sensitivity and specificity, and a Dawid-Skene label model turns labels into posteriors. A claim becomes a trusted label only when its posterior clears 0.95 under the *pessimistic* reliability bounds.
4. **Learning in order of risk.** Per-collection calibration and thresholds first (two parameters plus a cut, certified with Learn-then-Test, drift-tracked with adaptive conformal inference); then a retrieval re-ranker whose zero weights reproduce today's ranking; then a LoRA adapter on the shipped DeBERTa checker, trained on CPU with rehearsal and an L2 pull to the base weights.
5. **A ratchet, not a target.** A learned artefact ships only if it passes the frozen floors (swaps, human labels, RAGTruth risk cap), is no worse than the current champion on each, beats it on a private local holdout, and survives a shadow period. After promotion an e-process monitor on audit labels rolls it back automatically. Floors only ever rise.
6. **Two memories on three clocks.** This borrows the brain's complementary learning systems [refs 60, 61].
   - A fast *episodic claim memory* applies a human verdict the moment it is trusted, to the same claim on the same evidence revision. No retraining is needed.
   - Slow *consolidation* runs nightly: it replays old and new labels into calibration and the adapter, finds contradictions, and gates the result.
   - A third clock, per release, selects better *learning recipes* across the network, so each release learns a new collection from fewer labels. The headline metric is therefore labels-to-target, not only accuracy (section 6.7, 10).

A21 adds a hosted, opt-in **Commons**: per-claim consent, redaction, dedup against every evaluation set, contributor-partitioned training (which gives both a certified poisoning bound and cheap deletion), and models that reach users through the existing pinned model registry. Federated training is deferred until the contributor population is large enough for differential privacy to cost little accuracy; the conditions are stated in section 9.

The moat (section 12) is not hidden code. It is the consented, blind-reviewed, real-traffic claim dataset; the private held-out sets that make "Lumen-certified" mean something; the trained weights; the trademark; and the hosted team service. All of the local loop stays open, because it is what generates the data.

## 2. What exists today

Verified on `main` at 3479813.

| Piece | Where | What it does | Gap |
| --- | --- | --- | --- |
| Answer feedback | `crates/lumen-server/src/api/routes.rs:571-599`, `crates/lumen-store/src/meta.rs:1201` (`insert_feedback`), table `feedback` in `migrations/sqlite/0001_init.sql:79` | One verdict per trace: `helpful`, `wrong` or `wrong_source`, with an optional 2,000-character note | Answer level only. No claim id, no labeller id, no review mode, no consent, no model version |
| Review queue | `meta.rs:1180` (`weak_traces`) | Lists answer traces that abstained, fell below a confidence cut, or got non-`helpful` feedback | Feeds the gaps report only. Nothing learns from it |
| Claim checks | `traces.claims` (JSON), `ClaimCheck` in `crates/lumen-core/src/events.rs:46` | Per sentence: verdict, score, evidence spans, cited sources, status | Not addressable as rows; no stable claim id |
| Margins | `crates/lumen-verify/src/margin.rs` | One margin per backend (0.30 lexical, 0.35 NLI), or a fitted `Tuning` | Global; no per-collection fit |
| Statistics | `crates/lumen-stats` | `fixed_sequence` (Learn-then-Test), `certify_strata` (Mondrian), `ppi_mean` (prediction-powered inference), `EProcess` and `ConfidenceSequence`, the `monitor` e-value alarm, `miss_bound` (reviewer miss rate from planted controls) | Built for certification; reusable almost as-is for the loop |
| Blind review | `crates/lumen-certify` (`controls.rs`, `run.rs` `Labels`, `check_reviewer`) | Blind sentence flagging with planted controls and per-reviewer label files | Batch, CLI-driven; not connected to traces |

So the statistical machinery the loop needs is mostly present. What is missing is claim-level capture, a label model, the learners, and the gate-and-rollback runner.

## 3. Research: what transfers to a local-first CPU product

The test for each method: what it needs, how it fails, and whether it fits a deployment that may be a single person on a 5.8 GB laptop with tens to a few thousand labels a year.

### 3.1 Active learning and uncertainty sampling

- **What it is.** Choose which examples to label so that each label is worth the most: uncertainty sampling [Lewis and Gale 1994, ref 1], query-by-committee, and batch-diverse methods such as BADGE [ref 2]. Survey: [Settles 2009, ref 3].
- **Needs.** A model score per unlabelled item; a labelling budget.
- **Failure modes.**
  - Selected samples are biased, so any metric computed on them is biased [ref 4, 6].
  - Uncertainty sampling chases unlearnable outliers [Karamcheti et al. 2021, ref 5].
  - It gains little over random at very small budgets (cold start) [ref 2].
- **Fit.** Good, with two adjustments:
  - Keep a uniform audit stream for every estimate, and use active inference estimators where active labels must enter an estimate [Zrnic and Candès 2024, ref 6]; Lumen already has the PPI core in `lumen-stats::ppi_mean`.
  - Lumen gets a free committee: the cascade's fast and accurate tiers. Their disagreements are the most informative claims, which is query-by-committee at no extra cost.

### 3.2 Calibration, conformal methods and drift

- **What exists in the literature.**
  - Platt scaling, isotonic regression and temperature scaling [refs 7-9] map scores to probabilities.
  - Venn-Abers predictors give probability intervals that are calibrated under exchangeability [Vovk and Petej, ref 10].
  - Split conformal and conformal risk control give finite-sample guarantees on coverage or on a monotone risk [refs 11, 12].
  - Learn-then-Test certifies a threshold against any risk with a family-wise error guarantee [ref 13].
  - Under drift, adaptive conformal inference (ACI) adjusts the level online and keeps the long-run miscoverage within $(\max(\alpha_1, 1-\alpha_1)+\gamma)/(\gamma T)$ of target for *any* sequence, adversarial included [Gibbs and Candès 2021, ref 14]. Conformal PID control adds integral and forecasting terms [ref 15].
  - Label shift (a change in the supported share alone) can be corrected without labels by EM on the prior [Saerens et al. 2002, ref 16] or by black-box shift estimation [ref 17].
- **Needs.** Exchangeable calibration labels for the guarantees; time-ordered labels for ACI.
- **Failure modes.**
  - Guarantees break if calibration labels are actively selected (hence the audit stream).
  - ACI's guarantee is long-run, so with a few labels a week it reacts slowly.
  - Per-collection fits on small n are high-variance.
- **Fit.** Excellent: CPU-trivial, and the risk-control framing matches the RAGTruth risk cap. Lumen already ships `fixed_sequence` (LTT) and an e-value monitor. Use hierarchical shrinkage to the global fit for small n.

### 3.3 Learning from user feedback

- **Implicit signals.**
  - Clicks, dwell, copies and reformulations are abundant but biased: position bias makes clicked items look relevant because they were ranked high. Joachims et al. correct this with inverse propensity weighting, given propensities estimated by randomisation [ref 18]. Agichtein et al. show behaviour signals improve web ranking [ref 19].
  - Copilot's acceptance rate predicted perceived productivity better than finer persistence metrics [Ziegler et al. 2022, ref 20]. So a cheap implicit signal can be the right product metric even when it is the wrong training label.
- **Explicit signals.** These are sparse and higher quality, but still noisy and subject to anchoring: users shown a verdict tend to agree with it. This is the reason for blind review.
- **Bandits.**
  - Contextual bandits trade exploration and exploitation online [LinUCB, ref 21].
  - Interleaving compares rankers with far fewer users than A/B tests [Chapelle et al. 2012, ref 22].
- **RLHF, DPO and KTO.**
  - RLHF [ref 23] and DPO [ref 24] optimise a *generator* from preferences.
  - KTO needs only binary desirable or undesirable labels [ref 25], which matches thumbs feedback.
- **Fit.**
  - Implicit signals: use them for nomination, active-learning priority and retrieval features, never as verifier labels.
  - Bandits: only for UX parameters (how many claims to offer for review), never for safety thresholds. Exploration that changes a grounding verdict is not acceptable.
  - Interleaving: useful for retrieval in team deployments, opt-in.
  - RLHF, DPO and KTO: not applicable now. Lumen's verifier is a classifier, and answers are written by external LLMs. KTO becomes relevant only if B13's answer repair is ever trained locally; that is recorded as a later option.

### 3.4 Weak supervision and label models

- **What it is.**
  - Dawid and Skene model each labeller with a confusion matrix and estimate truth and confusions jointly by EM [ref 26]. Extensions include per-item difficulty (GLAD) [ref 27], learning from crowds jointly with a classifier [ref 28], and spammer detection (MACE) [ref 29].
  - Passonneau and Carpenter show model-based labels beat majority vote and agreement statistics for corpus quality [ref 30].
  - Snorkel aggregates noisy labelling functions with a generative label model [ref 31]. FlyingSquid gives closed-form triplet estimates about 170 times faster [ref 32].
  - Confident learning finds likely label errors from out-of-sample probabilities [Northcutt et al., ref 33].
  - Gold questions (planted known items) measure worker accuracy directly [Oleson et al. 2011, ref 34].
- **Needs.** Dawid-Skene needs several labellers per item for identifiability; triplet methods need at least three conditionally independent sources.
- **Failure modes.**
  - With one labeller (the common local case) the label model reduces to that labeller's estimated accuracy, so gold items are essential.
  - Correlated labellers inflate confidence.
  - EM has label-switching local optima when labellers are worse than chance.
- **Fit.**
  - Dawid-Skene, *anchored by planted controls*, is the right core. It is two parameters per labeller, so cheap, and the controls fix identifiability and label switching.
  - Snorkel-style labelling functions, such as heuristic weak labellers, are *not* used for verifier labels: they would re-introduce model-derived labels. Confident learning is used only to send suspected label errors back to review, never to flip labels.

### 3.5 Continual learning without forgetting

- **What exists.**
  - Elastic weight consolidation (EWC) penalises changes to weights that mattered for old tasks, weighted by the Fisher information [ref 35].
  - Rehearsal mixes old data into new training [ref 36]. L2-SP pulls weights towards the pretrained starting point [ref 37].
  - Adapters [ref 38], BitFit [ref 39] and LoRA [ref 40] train a small number of parameters. LoRA "learns less and forgets less" than full fine-tuning [Biderman et al. 2024, ref 41].
- **Needs.** For EWC, a Fisher diagonal for the base task. For rehearsal, a licensed replay set.
- **Failure modes.**
  - Forgetting of the general task, which shows up as swap and RAGTruth regressions.
  - Overfitting to a few hundred labels.
  - Silent drift of the INT8 export from the fp32 model.
- **Fit.**
  - Good at small ranks. The shipped models are DeBERTa-v3 small and xsmall class, whose fp32 weights are of the order of 0.3 to 0.6 GB. A LoRA adapter on attention projections trains on CPU in the budget **PM-4** measures.
  - Rehearsal needs a licensed replay pack: a sample of the B3 commercially clean data, subject to ADR 0022.
  - The maintainers compute an EWC Fisher diagonal once per release and ship it alongside the model.

### 3.6 Data flywheels in production

- **Tesla.** The "data engine": models run in shadow mode in the fleet. Hand-written triggers (221 reported in 2021) flag disagreements and rare scenes. Flagged clips become labelled training and test cases, and the loop repeats; the first vision-only release went round it seven times [ref 42].
  - Transfers: shadow mode, triggers, and turning each failure into a permanent regression test.
- **Search ranking.** Implicit feedback at scale with bias correction [refs 18, 19] and interleaving [ref 22].
  - Transfers: propensity-aware use of implicit signals; small-population comparisons.
- **Spam filtering.** "Report spam" is a classic feedback loop, and its weakness is poisoning: attackers who can label can subvert the filter [Nelson et al. 2008, ref 43].
  - Transfers: user labels are an attack surface.
- **Copilot-style products.** Acceptance rate as a north-star metric [ref 20].
  - Transfers: a cheap, honest product metric, not a training label.
- **The caveat.** Data advantages often saturate: once a model reaches the plateau of its learning curve, more data buys little. Data alone is rarely a durable moat [Casado and Lauten, ref 44]. Section 12 addresses this directly.

### 3.7 Federated learning and differential privacy

- **What exists.**
  - FedAvg trains across devices without moving raw data [ref 45].
  - DP-SGD adds clipped, noised gradients [ref 46]. User-level DP-FedAvg does the same per user [ref 47].
  - Secure aggregation hides individual updates [ref 48]. Local DP (RAPPOR) privatises each report [ref 49].
  - Google trained and deployed more than twenty Gboard language models with DP-FTRL at $\rho$-zCDP between 0.2 and 2, relying on public pretraining and very large client populations [Xu et al. 2023, ref 50].
- **Needs.** Large populations: DP noise is amortised over many clients per round. Also always-on coordination, and clipping that bounds each client's influence.
- **Failure modes.**
  - At hundreds of contributors, useful privacy budgets cost substantial accuracy (an expected scaling of DP-FL, not measured here).
  - Updates can be poisoned (3.8).
  - Free text is hard to protect: DP protects the training process, but sharing raw claim text is not covered by any DP guarantee.
- **Fit.**
  - Not at launch. Pooled sharing is done by explicit, per-claim consent with redaction and review, which is honest and simple.
  - DP is used for aggregate statistics: calibration histograms and gate telemetry.
  - Federated adapters are a later, conditional phase (F9) entered only when **PM-9** shows the DP accuracy cost at the real population size is below a stated bound.

### 3.8 Poisoning and Byzantine robustness

- **Attacks.**
  - Poisoning web-scale data is cheap: about 60 USD buys 0.01% of LAION-400M [Carlini et al., ref 51].
  - Federated backdoors survive averaging [Bagdasaryan et al., ref 52].
  - Label flipping by labellers is the spam-filter attack [ref 43].
- **Defences.**
  - Robust aggregation: Krum [ref 53], and coordinate-wise median or trimmed mean [Yin et al., ref 54].
  - Certified data sanitisation bounds [ref 55].
  - Deep Partition Aggregation (DPA): train base models on hash partitions and vote. One poisoned sample changes one partition, which gives a certified lower bound on how many insertions are needed to flip a prediction [Levine and Feizi, ref 56].
  - SISA training uses the same partitioning to make deletion cheap: retrain one shard [ref 57].
- **Fit.**
  - Locally, the main threat is a malicious or careless insider in a team. Controls, an influence cap, and a two-person rule for the dangerous label direction handle it.
  - In the Commons, partition by *contributor*. DPA then certifies a lower bound on how many contributors must collude to flip a verdict, and SISA turns consent withdrawal into retraining one shard. Head-only partitions keep this affordable.

### 3.9 Adaptive overfitting of gates

- **The problem.** A holdout queried repeatedly by a learning loop is overfitted by the loop itself.
- **The reusable holdout (Thresholdout).** It answers through a differentially private mechanism, so the holdout stays valid for many adaptively chosen queries [Dwork et al. 2015, ref 58].
- **Seldonian algorithms.** They return a model only if a high-confidence test says the safety constraint holds, and "no solution found" otherwise [Thomas et al. 2019, ref 59].
- **Fit.** Both are cheap and exactly the shape of section 7's gates.

### 3.10 Brain-inspired learning: what transfers

The owner proposed a bio-inspired blueprint: brain-style cognition, a learning-to-learn layer, evolution across generations, and three clocks of improvement. Each idea is taken at the level of its computational principle and kept only where it has engineering evidence and fits a grounding checker on a laptop.

| Idea | Computational principle and evidence | Use in Lumen | Verdict |
| --- | --- | --- | --- |
| Hippocampus and neocortex (complementary learning systems) | A fast store of specific episodes plus slow, interleaved learning of general structure avoids catastrophic interference [McClelland et al. 1995, ref 60; Kumaran et al. 2016, ref 61]. Non-parametric memory added to a parametric model improves it without retraining [kNN-LM, ref 62], and nearest neighbours in feature space give calibrated confidence signals [ref 63] | **L0 episodic claim memory** (6.4) is the fast store; L1 and L3 are the slow store | **adopt** |
| Sleep and replay consolidation | Offline replay of new interleaved with old experiences protects old skills [ref 60]. Replay in networks reduces forgetting [refs 36, 64] | **Nightly consolidation job** (6.7): label-model EM, rehearsal-mixed training, contradiction search, gates | **adopt**; it formalises 5.5 and 6.3 |
| Cerebellum: prediction error drives learning | Learn from predicted minus observed outcome, assigned to the part that was wrong | **Error routing** (6.5): each audit error is attributed to retrieval, claim splitting, the checker or calibration, and trains only that learner | **adopt** |
| Imagination and curiosity | Simulate counterfactuals and choose the most informative experiment | **Self-made probes** (6.6): mutations of a deployment's own human-verified claims make a local regression suite. Curiosity is active sampling (5.4) | **adopt**, labels by construction, capped |
| Prefrontal executive control | A controller separate from the learners decides what to learn, when, and when to defer | The **scheduler and gate runner** (7): budgets, clock timing, "keep the champion" | **adopt** as an explicit component |
| Learning to learn (meta-learning) | Learn the learning procedure from many tasks [MAML, ref 65]; population-based training evolves hyperparameters during training [PBT, ref 66] | **Clock 3 recipe selection** (9.4): the loop's own settings ($\kappa$, $\eta$, $\tau$, sampling weights, adapter rank) chosen per release from learn-sim and consented, DP-noised Commons telemetry. Metric: labels-to-target on a new collection | **adopt** at release scale; not per laptop |
| Evolution of architectures, a population of systems | Population search finds better configurations but overfits its selection set if run unchecked | A population of **recipes**, evaluated on private held-out sets through Thresholdout (ref 58); diversity kept by keeping the best recipe per domain, not one winner | **adopt, bounded** |
| Knowledge graph, semantic memory | Relationships between facts | The trusted-claim store doubles as a fact store, so two trusted claims that contradict each other flag a source conflict (existing contradiction detection) | **small**, later |
| World models, embodiment, multimodal perception, neuromorphic hardware, autonomous experimentation in the world | General-intelligence research with no tested path to better grounding verdicts | — | **reject**: no measurable gain for this product, and it breaks the local-first CPU budget |

The blueprint's strongest point transfers directly: measure improvement in the *ability to learn*, not only the score on a fixed benchmark. A higher score on the same benchmark each release may be overfitting. Fewer labels to reach the same quality on a collection never seen before is evidence of a better learner. Section 10 adds this as H8.

### 3.11 Summary table

| Technique | Use in Lumen | Where | Fits 5.8 GB CPU |
| --- | --- | --- | --- |
| Uncertainty and committee sampling | Active stream: tier disagreement, near-threshold, disputes | 5.4 | yes |
| Active statistical inference, PPI | Unbiased estimates that use active labels | 5.4, 10 | yes (`ppi_mean`) |
| Platt with shrinkage, Venn-Abers | Per-collection calibrated probability and interval | 6.1 | yes |
| Learn-then-Test | Per-collection threshold under the risk cap | 6.1 | yes (`fixed_sequence`) |
| ACI and conformal PID | Drift tracking of the threshold | 6.1 | yes |
| EM prior correction | Label-shift correction without labels | 6.1 | yes |
| Dawid-Skene anchored on controls | Label model | 5.2 | yes |
| Confident learning | Re-review of suspected label errors | 5.5 | yes |
| Propensity-weighted implicit feedback | Retrieval features, opt-in exploration only | 6.2 | yes |
| LoRA, rehearsal, L2-SP and EWC | Verifier adapter | 6.3 | yes, budget **PM-4** |
| Shadow mode, triggers, failure-to-test | Promotion path, regression suite | 7 | yes |
| Thresholdout, Seldonian test | Gate validity | 7 | yes |
| Robust aggregation, DPA, SISA | Commons training | 9 | hosted |
| DP-FTRL federated learning | Deferred (F9) | 9 | conditional |
| Episodic claim memory (complementary learning systems) | L0: trusted verdicts apply at once, per evidence revision | 6.4 | yes |
| Prediction-error routing | Each error trains only the component that caused it | 6.5 | yes |
| Construction-labelled probes | Local regression suite from verified claims | 6.6 | yes |
| Consolidation and three clocks | Nightly replay, training and gating; release-level recipe selection | 6.7, 9.4 | yes |
| RLHF, DPO, KTO | Not used (no local generator) | 3.3 | n/a |
| Bandits on safety thresholds | Rejected | 3.3 | n/a |

## 4. Signals and the R6b schema

### 4.1 Signal inventory

| Signal | Kind | Strength | Used for | Never used for |
| --- | --- | --- | --- | --- |
| Blind review label (supported, unsupported, contradicted, unsure) | explicit | label | all learners, gates, audit | — |
| Inline claim dispute or confirm, with reason | explicit, unblinded | nomination | queue priority; retrieval feature (reasons `wrong_source`, `missing_evidence`) | verifier labels |
| "Show me where": user selects the correct span or source | explicit | retrieval label | re-ranker positives | verifier labels unless blind-reviewed |
| Answer feedback `helpful`, `wrong`, `wrong_source` (exists) | explicit, coarse | nomination | queue priority | labels |
| Source opened, span copied, citation hovered | implicit | weak | re-ranker features (propensity-weighted when exploration is on) | labels |
| Reformulated query within 120 s, abandoned answer | implicit | weak negative | nomination, gaps | labels |
| Answer-repair suggestion accepted or rejected (B13) | explicit | product metric | later KTO option | verifier labels |
| Tier disagreement (fast vs accurate), near-threshold score | model | priority | active sampling | labels |
| Planted control outcome | control | ground truth | labeller reliability | training |

### 4.2 Schema (one migration, next free number after 0010)

Claims become rows. Today they live as JSON inside `traces.claims`. Everything below is local SQLite; nothing is transmitted.

```sql
CREATE TABLE claims (
    id TEXT PRIMARY KEY,                      -- blake3(trace_id || sentence_index)
    trace_id TEXT NOT NULL REFERENCES traces(id) ON DELETE CASCADE,
    collection_id TEXT,
    sentence_index INTEGER NOT NULL,
    claim_text TEXT NOT NULL,
    claim_hash TEXT NOT NULL,                 -- blake3(normalised claim)
    evidence TEXT NOT NULL,                   -- JSON [{source_id, revision, start, end, text_hash}]
    evidence_hash TEXT NOT NULL,
    verdict TEXT NOT NULL,                    -- shipped verdict shown to the user
    score REAL NOT NULL,
    scores TEXT NOT NULL,                     -- JSON per tier and per signal: fast, accurate, lexical, combiner
    model_id TEXT NOT NULL,                   -- registry id and content hash of every model used
    backend TEXT NOT NULL,
    lumen_version TEXT NOT NULL,
    artefacts TEXT NOT NULL,                  -- JSON ids of the calibration, threshold, reranker and adapter in force
    audit_p REAL NOT NULL DEFAULT 0,          -- inclusion probability in the audit stream
    active_p REAL NOT NULL DEFAULT 0,         -- inclusion probability in the active stream
    created_at INTEGER NOT NULL
);

CREATE TABLE labellers (
    id TEXT PRIMARY KEY,                      -- local random id; maps to a user or API key only in this table
    principal TEXT,                           -- user or key id; NULL once anonymised
    created_at INTEGER NOT NULL
);

CREATE TABLE judgements (
    id TEXT PRIMARY KEY,
    claim_id TEXT NOT NULL REFERENCES claims(id) ON DELETE CASCADE,
    labeller_id TEXT NOT NULL REFERENCES labellers(id),
    label TEXT NOT NULL,                      -- supported | unsupported | contradicted | unsure
    label_type TEXT NOT NULL,                 -- human | model | control   (model rows are stored for analysis, never trained on)
    review_mode TEXT NOT NULL,                -- inline | blind | adjudication
    stream TEXT NOT NULL,                     -- audit | active | nominated | control
    reason TEXT,                              -- wrong_source | missing_evidence | misread | outdated | other
    span TEXT,                                -- JSON user-selected evidence span, if any
    seconds REAL,                             -- time to label
    shown TEXT NOT NULL,                      -- JSON: exactly what the labeller saw (verdict? score? sources?)
    consent TEXT NOT NULL DEFAULT 'local',    -- local | share   (A21; per claim, per labeller)
    consent_at INTEGER,
    licence TEXT,                             -- data licence id the consent refers to, when shared
    created_at INTEGER NOT NULL
);

CREATE TABLE signals (
    id TEXT PRIMARY KEY,
    trace_id TEXT NOT NULL REFERENCES traces(id) ON DELETE CASCADE,
    claim_id TEXT,
    chunk_id TEXT,
    kind TEXT NOT NULL,                       -- open_source | copy_span | reformulate | abandon | repair_accept | repair_reject
    position INTEGER,                         -- displayed rank, for propensity correction
    explored INTEGER NOT NULL DEFAULT 0,      -- 1 if the ranking was randomised for exploration
    created_at INTEGER NOT NULL
);

CREATE TABLE artefacts (
    id TEXT PRIMARY KEY,                      -- content hash
    kind TEXT NOT NULL,                       -- calibration | threshold | reranker | adapter
    scope TEXT NOT NULL,                      -- collection:<id> | deployment
    parent_id TEXT,
    base_model TEXT NOT NULL,
    train_labels_hash TEXT NOT NULL,          -- hash of the sorted judgement ids used
    status TEXT NOT NULL,                     -- candidate | shadow | champion | retired | rolled_back | rejected
    gate_report TEXT,                         -- JSON, every gate value and its bound
    path TEXT,
    created_at INTEGER NOT NULL,
    status_at INTEGER NOT NULL
);

CREATE TABLE holdouts (
    id TEXT PRIMARY KEY,
    scope TEXT NOT NULL,
    claim_ids TEXT NOT NULL,                  -- JSON; frozen at creation; never trained on
    queries_used INTEGER NOT NULL DEFAULT 0,
    query_budget INTEGER NOT NULL,
    retired_at INTEGER
);
```

These fields satisfy R6b's list. Each trace and review now stores:

- the claim, evidence span, verdict and scores;
- the model and backend version;
- the labeller id;
- the label type (human or model) and the review mode (blind or not);
- a consent flag that defaults to not shared.

The two additions beyond R6b are `audit_p` and `active_p`, and the `shown` record. Without them the audit-stream estimators and the anchoring analysis are impossible after the fact, so they belong in the first migration: there will be no backfill.

`lumen certify` label files map onto `judgements` with `review_mode = 'blind'`. The existing `feedback` table stays as it is, and each feedback row also writes a `nominated` judgement-less queue entry.

## 5. Label quality: from noisy users to trusted labels

### 5.1 The review flow

1. **Nominate.**
   - From the active stream: score priority $q_i$, section 5.4.
   - From the audit stream: uniform with probability $\rho_a$.
   - From inline disputes or confirms, and from answer feedback.
2. **Blind review.** The labeller sees the claim, the cited sources and a source browser, but not the verdict, the score or the user's inline judgement. Labels: supported, unsupported, contradicted, or unsure. A user's own inline judgement on a claim never counts as that user's blind label for the same claim.
3. **Controls.**
   - A share $c$ of each queue (default 0.15) is planted controls.
   - *Negative* controls are mutated copies of a supported claim: number, entity and date swaps, negation, scope change, built with the existing B3 and `lumen-certify` mutation code.
   - *Positive* controls are claims verbatim or minimally paraphrased from the cited span.
   - Once a deployment has adjudicated items, *natural* controls are drawn from them too, because synthetic controls are easier than natural items (5.3).
4. **Label model** (5.2): labeller reliabilities and per-claim posteriors.
5. **Acceptance** (5.3): trusted labels, disagreement routing, adjudication.

### 5.2 Labeller reliability and the label model

Truth for the verifier is binary: $y_i \in \{1 = \text{supported}, 0 = \text{not supported}\}$. Contradicted counts as not supported for training, and the three-way label is kept for analysis and A21.

Each labeller $j$ has a sensitivity $a_j = P(\ell_{ij}=1 \mid y_i=1)$ and a specificity $b_j = P(\ell_{ij}=0 \mid y_i=0)$. These are the two-coin Dawid-Skene model [ref 26]. The priors are

$$a_j \sim \mathrm{Beta}(\kappa\,\bar a,\ \kappa(1-\bar a)),\qquad b_j \sim \mathrm{Beta}(\kappa\,\bar b,\ \kappa(1-\bar b)),$$

with population means $\bar a, \bar b$ from the B3 blind-review agreement data and a prior strength $\kappa = 10$ (**PM-2** checks this choice in simulation). Controls update the posteriors in closed form:

$$a_j \mid \text{controls} \sim \mathrm{Beta}(\kappa\bar a + \mathrm{TP}_j,\ \kappa(1-\bar a) + \mathrm{FN}_j),$$

and the same for $b_j$ with TN and FP on negative controls.

**Item posterior.** For claim $i$ in collection $c$, with prevalence $\pi_c$ and labellers $J_i$:

$$\operatorname{logit} P(y_i = 1 \mid \ell) = \operatorname{logit}\pi_c + \sum_{j \in J_i} \Big[\ell_{ij}\log\frac{a_j}{1-b_j} + (1-\ell_{ij})\log\frac{1-a_j}{b_j}\Big].$$

**EM.**

- The E-step computes these posteriors for non-control items. Controls enter with known $y$.
- The M-step sets $a_j, b_j$ to posterior means given soft counts, and $\pi_c$ to the mean posterior over the collection's audit items, which are unbiased for prevalence.
- Run to convergence, typically in tens of iterations over thousands of items: milliseconds on CPU.
- Controls anchor the solution, so the label-switching optimum (everyone worse than chance) cannot win.
- With a single labeller the EM step is skipped and the reliabilities are the control posteriors alone.

**Pessimistic weights.**

- For *acceptance* decisions, plug in the 5% posterior quantiles $a_j^{lo}, b_j^{lo}$ instead of the means.
- A new labeller with few controls therefore carries little weight, even if their observed accuracy is perfect.
- A labeller with fewer than 20 controls answered, or whose $a_j^{lo}$ or $b_j^{lo}$ is below 0.70, carries zero weight. Their labels are kept, but they only nominate.

**Worked example.** Take $\pi_c=0.5$.

- One blind labeller with $a^{lo}=b^{lo}=0.95$ who says "supported" gives posterior odds $0.95/0.05=19$, a posterior of exactly 0.95: accepted at the threshold.
- A labeller at 0.90 gives 0.90: not accepted, so a second labeller is needed. Two agreeing at 0.90 give odds 81, a posterior of 0.988: accepted.

### 5.3 Acceptance, agreement and asymmetry

A claim becomes a **trusted label** when all of these hold:

1. The posterior is at least $\tau = 0.95$ or at most $1-\tau$ under pessimistic weights.
2. At least one label is blind.
3. The claim is not a control, and is not in any frozen evaluation set (hash check against every set in `benchmarks/labels` and `benchmarks/reference`).
4. **Asymmetric rule.** In deployments with two or more active labellers, a claim whose trusted label is *supported* while the champion said *not supported* (a label that would teach the model to loosen) needs two independent blind labels.

Rule 4 follows the plan's principle that keep rules only ever tighten. Loosening errors are the ones the RAGTruth risk cap exists to prevent, so they need more evidence. Tightening labels need one.

Other rules:

- **Disagreement** ($\tau > $ posterior $> 1-\tau$ after two labels) goes to adjudication. A third labeller or the deployment owner decides in `adjudication` mode, and the item becomes a natural control candidate.
- **Agreement monitoring.** For teams, Cohen's $\kappa$ (pairwise) or Krippendorff's $\alpha$ (more than two labellers) is computed on doubly-labelled audit items. Adapter training (6.3) is blocked while $\kappa < 0.60$, the same floor as the human-label gate in the plan's B2 notes. Calibration may still use labels, because it is gated on risk directly.
- **Synthetic-control optimism.** Control accuracy over-estimates accuracy on natural items. Until a deployment has at least 50 natural controls, the reliabilities used are the minimum of the synthetic-control and B3-population estimates. **PM-3** measures the size of the gap on B3 data.

### 5.4 Sampling design and unbiased estimates

Every new claim $i$ gets:

- an audit inclusion probability $\rho_a$ (default $0.02$, capped by a daily budget);
- an active inclusion probability $\rho_i^{act} = \min\{1,\ \beta\,q_i\}$, where

$$q_i = w_1\,\mathbb 1[\text{fast and accurate tiers disagree}] + w_2\,\big(1-|2\,\hat p_i-1|\big) + w_3\,\mathbb 1[\text{inline dispute}] + w_4\,\mathbb 1[\text{answer feedback} \neq \text{helpful}],$$

with $\beta$ set so that expected daily nominations match the user's review budget (default 10 claims a day; a team setting). Both probabilities and the draw are stored (`audit_p`, `active_p`).

Any population quantity (a risk, an accuracy, a prevalence) is estimated two ways:

- **Audit only.** Horvitz-Thompson, $\hat\theta = \frac1N\sum_i \xi_i\,y_i/\rho_a$. Simple and unbiased; it is used for gates.
- **Active inference** [ref 6]. $\hat\theta = \frac1N\sum_i \big[f(x_i) + (y_i - f(x_i))\,\xi_i/\pi_i\big]$, with $f$ the model's prediction and $\pi_i$ the total inclusion probability. Unbiased for any $f$, with lower variance when $f$ is good, and computed with `lumen-stats::ppi_mean`. It is used for dashboards and measurement.

### 5.5 Label hygiene

- **Confident-learning audit** [ref 33]. Monthly, or when the trusted set grows 20%, compute out-of-fold probabilities from the current adapter or calibration. Trusted labels whose label class is among the least likely go back to blind review by a *different* labeller. Labels are never flipped automatically.
- **Noise propagation into gates.** Let $m$ be the upper bound on the reviewers' miss rate: the probability that an unsupported claim is labelled supported. `lumen-stats::miss_bound` already computes it from control tiers. The true false-support risk then satisfies

$$R_{\text{true}} \le R_{\text{obs}} + m.$$

A true error is either observed as an error, or its label is a miss, which happens with probability at most $m$. Gates use $\mathrm{UCB}(R_{\text{obs}}) + m^{\mathrm{UCB}}$, so noisier review makes the loop more conservative, never less.

### 5.6 Implementation notes (S3)

- Module `lumen-stats::labels` is pure. `lumen learn labels` recomputes reliabilities, trusted labels and the run summary from the local judgements; `lumen learn fit` and `lumen learn estimate` run the same code on JSON for the learn-sim harness.
- Votes are blind and adjudication labels of non-control claims. `unsure` is an abstention: it is neither a vote nor a control hit or miss. Planted controls only anchor reliabilities and are never claim labels.
- The 5% quantiles come from the control-only Beta posteriors, so the weights never rest on the model's own soft labels. Until 50 natural controls exist the weights are also capped at the population means, which is why one blind label at the default prior (0.9) is never trusted on its own.
- "Active labellers" are those with at least one counted vote. The two-person rule counts distinct blind labellers with positive weight.
- Prevalence is estimated per collection from labelled audit-drawn claims. The reviewer miss bound is `miss_bound` over two tiers: the local controls of weighted labellers and, when given, a population reference.
- Claims that need a second label, need adjudication or are flagged for re-review are nominated with `--enqueue`; labels are never flipped automatically.

### 5.7 Difficulty bands (S4b)

Controls are easier than natural claims, so control-based reliabilities overstate accuracy on real items. S4b removes the cause and corrects the estimate.

- **Band.** The difficulty proxy is the checker's stored score, measured against the cut that produced that claim's shipped verdict. The cut is recorded at capture as `cut` in each tier object of `claims.scores` (additive; from `lumen_verify::claims::thresholds` for the tier's backend, read-only). Claims captured before this change fall back to the registry default for the claim's backend (0.6 lexical, 0.5 otherwise; a test pins these to lumen-verify). `band_of_score(score, cut)` takes the margin `|score - cut|`, scaled by the score range on that side of the cut so that it equals the raw margin at a cut of 0.5, and returns 0 (scaled margin 0.35 or more), 1 (0.15 to 0.35) or 2 (under 0.15, near the cut). A tuned model record can move the real cut; the registry default does not see it, so such claims are banded against the default.
- **Matched controls.** `review_items.difficulty_band` (migration 0014) stores the band of every served item, real or control. A control is planted in the band whose share of controls lags furthest behind the share of real items served to that reviewer, with the waiting queue standing in until 10 real items have been served. A negative control uses the smallest clean mutation (fewest words changed), and the base claim's band is the control's band. That is a known proxy limit: the mutant's own checker score would differ, but the base band is what the reviewer's difficulty matching should track. PM-3 (the B3 blind-review agreement files) is the measurement that validates the proxy, and it is still pending.
- **Band-aware reliability.** `fit_with_bands` estimates sensitivity and specificity per labeller and band. The population band mean is the prior mean shrunk by `band_strength` (default 20) pseudo-controls. A labeller's band prior is that mean shifted in logit space by the labeller's skill, which is the shrunk average residual over bands, so a labeller whose controls were mostly easy gets no credit on hard bands. The 5% quantile of the band's control-only Beta posterior is that band's weight, with the same 0.70 floor, 20-control gate and population cap as before. A vote on a claim is weighted by the band of that claim. A band with no weight carries no vote.
- **Why not hard controls only.** The fallback of estimating from hard-band controls alone discards most controls and cannot give a weight for the easy band. Hierarchical pooling was stable in simulation (ledger in `benchmarks/results/learnsim/README.md`), so the fallback was not needed.
- **Compatibility.** Without `items[].band` and `controls[].bands`, `lumen learn fit` gives the same output as before. The JSON adds an optional `bands` array to each reliability row and `banded: true` when the band model ran. Controls without a band are left out of the band estimates and still count in the pooled ones.

### 5.8 Implementation notes (S5)

- `lumen-stats::{calibrate, gate, recipe}` hold the whole recipe as pure code. `lumen learn calibrate` runs it on JSON for the learn-sim harness, and the store runs the same code for `lumen learn update` and after a review label.
- **Verdict rule.** A cut equal to the shipped one leaves every recorded verdict as it is. A stricter cut removes supported verdicts below it; a looser one adds them between it and the shipped cut.
- **Serving.** The champion cut is stored, shown and monitored. It is not applied to served verdicts, and that is intended: learn-sim did not show that the recipe helps (H1 failed), and 5.8 makes applying it a separate change. That change belongs in `lumen-server` only: after the report, a `supported` sentence that is not a verbatim quote and scores under the scope's champion cut becomes uncertain, the summary and the Ask abstain gate are recomputed, and the capture row keeps the shipped verdict with the applied cut beside it. It needs no edit to `crates/lumen-verify` or to `lumen-core` `text.rs`. Certified and replayable responses are recomputed by `lumen-verify`, so they stay on the shipped cut; adding the cut to the certificate format would touch `lumen-verify` and the fingerprint guard and is not part of it. While every champion cut equals the shipped cut, verdicts stay byte-identical. A champion cut that moves any verdict needs a fresh fit measurement first, and the `deployment` scope's cut is a deployment-wide threshold, so it must pass G1 before it is applied.
- **Recorded and applied cut.** Capture records `thresholds(backend).supported` as the cut (0.5 NLI, 0.6 lexical). The Ask path decides at that cut; `/v1/verify` and the proxy decide at the cut plus the backend margin (0.86 NLI, 0.90 lexical). So on the `deployment` scope a champion cut between the recorded and the applied cut would change no verdict, and difficulty bands for those claims are measured from the recorded cut. This predates S5. The gates now follow Ask: G3 decides at the recorded cut (6.10), and `/v1/verify` stays stricter by design, so its released set is a subset of Ask's.
- **Noise charge.** Gates charge `UCB(R_obs) + m` with `m = max(miss_bound.upper, 0.055)`. The floor is above the cap of 0.05, so no looser cut can be certified at any number of labels, and better label-noise evidence cannot lower the charge below the floor. This is intended, not a defect. The floor is the measured error of trusted labels on natural claims (S4b, gap 0.6). `miss_bound.upper` comes from planted controls, and V2 showed that controls overstate natural accuracy, so letting it lower the charge would trust the number known to be optimistic. With label error at 5.5%, a false-support risk of 5% cannot be told apart from label noise, so no evidence can certify it. The loosening path of 6.1(b) stays closed until a natural-item measurement (PM-3, from the B3 blind-review files) or a deployment's own difficulty-matched control bound lowers the floor in a reviewed change. A loosening candidate is refused at once with gate `G3_noise_charge` and does not spend a holdout query. Tightening needs no certificate.
- **Gate reads.** G2 and the non-inferiority check read the paired change, candidate minus champion, of the false-support risk and of the error rate through Thresholdout, so both sides always come from the same sample. Their report value is that change and their bound is 0.
- **Registry.** Artefacts are content-addressed and never edited (table `artefacts`, migration 0015 adds `payload`); `champions` holds one pointer per scope and kind, moved in one transaction. A claim without a collection belongs to the scope `deployment`.
- **Holdouts.** A scope freezes `max(100, 30%)` of its audit labels once it has 200, reads them through Thresholdout with a budget of 20 queries, then retires them into training.
- **Drift.** ACI and the e-process replay the audit labels since the last rollback, in the order their last blind vote arrived, from the cut that rollback restored, so the step gives the same result however often it runs. A label that arrives after a rollback feeds the monitor even when its claim is older.
- **Regression cases.** A rollback records the audit errors behind the alarm in `regression_cases`, sends them to blind review again and keeps them from retention.
- **G1.** G1 applies to deployment-wide thresholds. No threshold artefact changes a served verdict in this version, so the floors are untouched; the `deployment` scope's cut must pass G1 before it is applied (see Serving). A calibration artefact changes only the displayed probability.

## 6. What learns, and how

The learners come in order of risk and of labels needed. Each produces an immutable artefact (table `artefacts`) that goes through section 7's gates.

### 6.1 Per-collection calibration and thresholds (L1)

There are three parts: a calibrated probability shown to users, a threshold under the risk cap, and drift control.

**(a) Calibrated probability.** Platt in logit space with a hierarchical prior centred on the global fit:

$$\hat p_i = \sigma\big(\alpha_c\,\operatorname{logit}(s_i) + \beta_c\big),\qquad (\alpha_c,\beta_c) \sim \mathcal N\big((\alpha_0,\beta_0),\ \operatorname{diag}(\sigma_\alpha^2,\sigma_\beta^2)\big).$$

The MAP fit is two-parameter Newton on audit labels, done in microseconds. With few labels it stays at the global fit; with many it becomes the collection's own [refs 7, 9]. When the collection has at least 50 audit labels, a Venn-Abers interval $[p^0_i, p^1_i]$ is also shown [ref 10]. A wide interval is an honest "this collection is still being learned".

**Label-shift correction.** Between labels, the supported share of a collection can move: a new document set, or a new kind of question. The EM prior adjustment of Saerens et al. [ref 16] re-estimates $\pi_c$ from unlabelled scores and shifts $\beta_c$ by $\operatorname{logit}\hat\pi_c - \operatorname{logit}\pi_{c,0}$. It needs no labels, but it is used only for the displayed probability, never to loosen a threshold.

**(b) Threshold under the risk cap.** Let $R_c(\lambda)$ be the collection's false-support risk at cut $\lambda$, with the same functional as `benchmarks/aggrefact/ragtruth_risk.py` (the M57 rule), estimated on audit labels. The cap is $\alpha=0.05$. Learn-then-Test [ref 13] with `lumen-stats::fixed_sequence` works as follows:

- Order cuts from strict to loose, $\lambda_1 > \lambda_2 > \dots > \lambda_K$, starting at the global shipped cut $\lambda_g$ and moving looser only.
- Test $H_k: R_c(\lambda_k) > \alpha$ with a binomial p-value on the label-noise-inflated count (5.5).
- Reject in order and stop at the first failure. Take $\hat\lambda_c$ as the loosest rejected cut, or $\lambda_g$ if none is rejected.

**Guarantee.** $P\big(R_c(\hat\lambda_c) \le \alpha\big) \ge 1-\delta$ under exchangeability of audit claims [ref 13].

**How many labels this needs.** With zero observed errors, the one-sided 95% upper bound on a binomial rate is about $3/n$ (the rule of three). So loosening below the global cut needs roughly $n \ge 60$ audit claims *in the risk's denominator* before even the first step is certified. Until then the collection uses $\lambda_g$. This is intended: the loop earns the right to loosen.

**Tightening.** Moves towards *stricter* cuts need no certificate. Drift control (c) can raise $\lambda_c$ at any time.

**(c) Drift.** There are two mechanisms, because labels are sparse.

1. **ACI on the cut** [ref 14], driven by each new audit label $t$ in time order. Let $e_t = \mathbb 1[\text{shipped verdict supported} \wedge y_t = 0]$. Then

   $$\lambda_{t+1} = \operatorname{clip}\big(\lambda_t + \eta\,(e_t - \alpha),\ [\hat\lambda_c, 1]\big).$$

   This is the quantile-tracking (P) form of conformal PID [ref 15]. The long-run error-rate bound holds for any label sequence [ref 14]. The lower clip $\hat\lambda_c$ is the loosest certified cut from (b), so ACI can tighten freely but never loosens past LTT's certificate. $\eta$ is set in learn-sim (**PM-5**).
2. **E-process alarm.** The existing `lumen-stats` monitor runs a betting e-process on $e_t$ against the null "error rate $\le \alpha$". When the alarm fires (anytime-valid, controlled lifetime false-alarm rate), three things happen:
   - the collection reverts to the stricter of $\lambda_g$ and its last certified cut;
   - $\rho_a$ doubles for 30 days;
   - an event appears in the Observatory.

**Artefact.** `calibration` and `threshold` artefacts per collection: a few floats, a JSON gate report, and the label hash.

### 6.2 Retrieval re-ranking from feedback (L2)

**Labels for retrieval**, per (query, chunk) pair:

| Source | Value | Weight |
| --- | --- | --- |
| Blind-confirmed supported claim, chunk holds its evidence span | relevant | 1.0 |
| "Show me where": user-selected span's chunk | relevant | 1.0 |
| Blind-confirmed unsupported claim with reason `wrong_source`, cited chunk | not relevant | 0.7 |
| Inline dispute `wrong_source` or `missing_evidence`, answer feedback `wrong_source` | not relevant | 0.3 |
| Source opened or span copied (implicit) | relevant | IPS weight, only with exploration on (below) |

**Model.**

- A per-collection logistic re-ranker over features already computed by the pipeline:
  - stage scores: dense cosine, BM25, fused rank, cross-encoder score;
  - chunk support prior $\tilde s_c = (s_c + 1)/(n_c + 2)$ (Beta-Binomial over "evidence confirmed when retrieved");
  - document revision age;
  - query-cluster affinity, using the existing projections clusters.
- It adds a learned delta to today's fused score: $\text{score}' = \text{score} + w^\top \phi$, with $w$ trained by a pairwise logistic loss on (relevant, not relevant) pairs from the same query, and an L2 penalty on $w$.
- **Safe default by construction.** $w=0$ is exactly today's ranking, and small data keeps $w$ near zero.

**Implicit feedback.**

- It is used only when the deployment opts into exploration (default *off*).
- Exploration swaps adjacent results at positions $k$ and $k+1$ with probability 0.05. That randomisation estimates position propensities $p_k$ [ref 18], and clicks are weighted $1/p_k$.
- Without exploration, implicit signals do not train the re-ranker. Unrandomised click data cannot separate position from relevance.

**Gates (in addition to 7).**

- Replay on the collection's labelled (query, relevant chunk) pairs: recall@k of confirmed evidence must not drop, and must improve with a paired test to ship.
- The repository's retrieval evaluation sets (chunk gold) must not regress.
- Because retrieval changes the verifier's inputs, the end-to-end risk gate (7, G3) runs on answers recomputed with the candidate ranker.
- Team deployments may run team-draft interleaving [ref 22] during shadow.

### 6.3 Verifier adapters on CPU (L3)

**When.** These conditions must all hold, and their values are tuned by **PM-6**:

- $n \ge 500$ trusted labels, at least 100 per class;
- $\kappa \ge 0.60$ in team mode;
- the deployment has opted into "local model training".

**What trains.** On the shipped grounding checker (B4's DeBERTa-v3 small or xsmall class), in three escalating options. Each must beat the previous one under the gates to be used.

1. **Head-only:** re-fit the classifier head on frozen pooled features, cached once per claim. Seconds to minutes.
2. **BitFit:** biases plus head [ref 39].
3. **LoRA** on query and value projections, rank 8, $\alpha=16$ [ref 40].

**Objective.**

$$\mathcal L(\theta) = \underbrace{\sum_{i\in T} w_i\,\mathrm{BCE}\big(f_\theta(x_i),\ \tilde y_i\big)}_{\text{trusted local labels}} + \underbrace{\gamma\sum_{r\in\mathcal R}\mathrm{BCE}\big(f_\theta(x_r), y_r\big)}_{\text{rehearsal}} + \underbrace{\tfrac{\mu}{2}\sum_k F_k\,(\theta_k-\theta_{0,k})^2}_{\text{EWC}} + \tfrac{\nu}{2}\|\theta-\theta_0\|^2$$

- $\tilde y_i$ is the label-model posterior (soft label) and $w_i = |2\tilde y_i - 1|$.
- $\mathcal R$ is the shipped rehearsal pack: a licensed, stratified sample of the B3 version 3 training data, at most 20,000 pairs, subject to ADR 0022. It is mixed 1:1 per batch [ref 36]. Rehearsal replays the base model's own training data, so it adds no new label source. A20 says "own human labels only", though, so the owner decided it (decision 6): the pack ships.
- $F$ is the release's Fisher diagonal, computed once by the maintainers and shipped with the model. It is restricted to the trainable parameters [ref 35].
- The $\nu$ term is L2-SP [ref 37]. For LoRA it is the norm of $BA$.
- LoRA alone already forgets less than full fine-tuning [ref 41]. Rehearsal and EWC are there because the floors (swaps, RAGTruth) are exactly "old tasks".

**Where it runs.**

- An optional Python extra, `lumen-lab learn` (CPU torch and `peft`), started by the server as a background job, one at a time. This follows the machine-sharing rule; there is no GPU assumption.
- Hardware tiers: the budgets here are the `lite` tier (the 5.8 GB laptop). Larger tiers, a GPU, larger checker bases and the way every tier keeps the same gates are in `docs/design/self-learning-hardware-tiers.md`. Nothing in this section changes.
- Output: merged weights, exported to ONNX, quantised QInt8 per channel (B1 found QUInt8 about 1.4 times slower), and parity-checked against fp32 with the plan's P-B9 rule (Spearman at least 0.99, largest gap at most 0.03). Measured on this checker (6.11), no int8 recipe holds that rule on both floor sets and runs faster than fp32, so an adapter ships as int8 only when its own export passes and otherwise ships as the exact fp32 export.
- The product loads the result through the existing ONNX path, pinned by content hash.

**Budget (PM-4).**

- Peak RAM must stay at or below 2.0 GB during training, the accurate tier's RAM target.
- Wall time for 2,000 labels times 3 epochs plus rehearsal must fit an overnight window on a 4-core laptop.
- Estimate before measurement: the adapter adds well under 1% of base parameters, and fp32 activations for batch 8 at 256 tokens on a small DeBERTa fit within that RAM.

**Scope.** Adapters are per *deployment*, not per collection: a merged checker is hundreds of MB. Per-collection specialisation comes from L1. Retired adapters are deleted after 30 days and kept only as hashes.

### 6.4 Episodic claim memory (L0)

This is the fast half of the complementary-learning-systems pair (3.10). A trusted verdict should change behaviour the moment it exists, not after the next training run.

**Exact memory.**

- Key: (normalised `claim_hash`, `evidence_hash`). The evidence hash includes source id, revision and span (ADR 0014).
- On a hit, the shipped verdict is the remembered human verdict, marked in the UI and the trace as "verified by review on date". The checker's own score is still computed and logged, so disagreements stay measurable.
- **Invalidation.** When a source gets a new revision, its memory entries no longer match, by construction. A remembered verdict is never applied to changed evidence.
- **Asymmetry.**
  - Entries that tighten (remembered not supported, checker said supported) apply as soon as the label is trusted.
  - Entries that loosen apply only if the label passed the two-person rule (5.3) or, in single-labeller deployments, a stricter posterior $\tau_{loosen} = 0.99$. One labeller reaches 0.99 only with a reliability lower bound near 0.99, so loosening entries are rare without a second labeller. This is intended.
- **Oversight.**
  - Memory-decided claims are sampled into the audit stream at $2\rho_a$, so their error rate is estimated like everything else.
  - The 6.1(c) e-process includes them. Its alarm disables loosening entries until re-review.
  - Confident-learning re-review (5.5) covers memory entries too.

**Near memory.**

- A kNN index over embeddings of (claim, evidence) pairs with trusted labels, using the embedding model the deployment already runs.
- It never overrides a verdict. It supplies two features to calibration and the combiner: the similarity-weighted label of the $k=8$ nearest trusted pairs, and the distance to them. Distance in feature space is itself a confidence signal [ref 63], and non-parametric memory improves a fixed model without retraining [ref 62].
- These features change verdicts only through L1 and L3 artefacts, so they pass the gates.

**Cost.** An entry is a few hundred bytes plus one embedding, so 100,000 trusted claims take tens of MB. Lookup is one hash probe and one kNN query.

The value depends on how often real traffic repeats a claim on the same evidence, which is unknown (**PM-12**). AggreFact has no repeats, so learn-sim models them explicitly (10.1).

### 6.5 Error routing

Inspired by the cerebellar principle (3.10), a prediction error should train the part that made it, and only that part.

When a trusted label disagrees with the champion, the blind reviewer answers one extra question: *was the evidence among the sources shown?* The answer is yes, partly, or no, with the "show me where" picker. The error is then routed:

| Case | Routed to | Not routed to |
| --- | --- | --- |
| Label supported, evidence not in the retrieved chunks | L2 positive for the chunk the reviewer picked | the checker |
| Label supported, evidence in a retrieved chunk but not in the checker's input span | alignment case log (B5 class); L2 | the checker |
| Reviewer marks the sentence as several claims, some unsupported | decomposition case log (B6 class); Commons with consent | the checker |
| Evidence was in the checker's input and the verdict was wrong | L3 example; L1 | — |
| Score within the near-threshold band and the label is on the other side | L1 only | L3 |

The safety point is the first row. Training the checker that a claim is "supported" when its evidence was never in the checker's input teaches it to accept unsupported claims: exactly the hallucination it exists to catch. Unrouted training would do this. **H9** measures the damage in learn-sim.

### 6.6 Self-made probes (imagination)

- **Generation.** From each trusted *supported* claim, the consolidation job builds counterfactual variants with the existing B3 and `lumen-certify` mutators:
  - entity, number and date swaps, using values from the same collection;
  - negation;
  - scope changes.

  Each variant is labelled not supported *by construction*, with `label_type = synthetic`.
- **Use.**
  - They form a per-deployment regression suite: a local G1 in the deployment's own domain. A candidate must catch at least as many as the champion (G2 ratchet).
  - They are also the deployment's backdoor probes (8.2).
- **Never as labels.** Probes never train and never enter risk estimates. This follows A20's "own human labels only". Owner decision 7 confirms this: probes are never training data.
- **Validity.** Some mutations stay true, for example a swap to a synonym. Only mutation types whose blind-review agreement with the construction label is at least 0.97 are used (**PM-14**, measured from B3 review files and the `b3-label-check` sheets).

### 6.7 Consolidation and the three clocks

The learners run on three schedules. The *executive*, the scheduler and gate runner in section 7, is a component separate from every learner. It owns the budgets and decides what runs.

| Clock | When | What runs |
| --- | --- | --- |
| 1 Fast | each request and each new label (milliseconds) | L0 lookups and kNN features; ACI cut update; e-process step; shadow scoring of the challenger |
| 2 Consolidation ("sleep") | nightly, when the machine is idle (and on mains power for laptops), one heavy job at a time | below |
| 3 Evolution | each release (months) | recipe selection across the network (9.4); Commons-trained base models (9) |

The nightly consolidation job runs these steps in order, and stops early under memory pressure:

1. Label-model EM over all judgements; update reliabilities; list confident-learning re-reviews.
2. Re-fit L1 for every collection with new audit labels.
3. Replay: build the training mix by interleaving new trusted labels with older ones and the rehearsal pack [refs 60, 64]. This is the "novel plus familiar" replay that protects old skills.
4. Re-fit L2, and L3 when its conditions hold (6.3). The executive gives the night's compute to the learner with the most routed errors (6.5), weighted by that learner's measured gain per label in learn-sim.
5. Contradiction search: pairs of trusted claims on overlapping evidence with opposite labels go to adjudication. Trusted claims that contradict each other across sources are surfaced as source conflicts.
6. Generate and refresh probes (6.6).
7. Run the gates (7). Promote passing candidates to shadow, and move shadow candidates that finished to champion.
8. Write a consolidation report to the Observatory: what changed, why, and with what evidence.

The built job reports its steps in this order (labels, calibration, replay, rerank, contradictions, probes, gates), with the work that has no step of its own (allocation, near memory) placed beside the step it feeds; a test pins the order. The probe gate of a threshold promotion therefore reads the probes of earlier nights, not tonight's (6.9).

### 6.8 What does not learn

- Answer generation (external LLMs).
- Chunking.
- The swap, negation and date guards.
- The release-level presets. These change only through the plan's dev, test and release process.

The loop never edits the frozen benchmarks and never reads test or lock splits.

### 6.9 Implementation notes (S5b)

- **Exact memory.** `lumen-stats::memory` holds the admission, asymmetry, routing and serving-gate rules; `lumen learn memory` runs them on JSON for learn-sim. The store looks a pair up by `(claim_hash, evidence_hash)` within one collection over trusted labels, so a new revision cannot match. A claim with no evidence is never remembered: its empty evidence hash would match the same sentence in unrelated answers. Labels of one pair that disagree are not remembered. A loosening entry needs two distinct blind supporting labellers across the pair's trusted claims once two labellers are active, else a pessimistic posterior of 0.99, and is off after an e-process alarm newer than the label.
- **Serving and its gate.** Every hit is recorded beside the claim (`artefacts.memory`) and doubles its audit probability; the base probability is kept there too, and the uniform audit stream of 5.4 (calibration, cut, e-process) reads the claim at that base rate, so the extra draws do not over-weight repeats. On the Ask path a hit that would change the verdict (tighten or loosen) is served only once the scope's memory gate passes. The gate is an anytime-valid test over the audited flips, in label order: a flip is right when its trusted label agrees with the remembered verdict. It bets 0.5 on "memory is right more often than the checker" and serves memory once the e-value reaches $1/\delta = 20$ (eight straight wins at least), then bets the other way and returns to shadow if that e-value reaches 20. So a deployment's own audit labels must show the memory beats the checker before any verdict changes, and keep showing it. This gates tightening too, which 6.4 would apply at once, because H7 failed its prereg bar. A served claim's `claim_check` event carries `memory` (remembered verdict, date, the checker's verdict and status) beside the claim, in a `CheckedClaim` event wrapper (`lumen-core` `events.rs`), so `lumen-verify`'s `ClaimCheck` and its fingerprint are untouched; the answer view marks it "reviewed" with the date; the checker's score is unchanged, and the capture row keeps the checker's verdict, so routing, calibration and the risk estimates learn from the checker, not from memory. A guarded claim (contradicted or stale) is never loosened. `LUMEN_LEARNING_MEMORY=0` turns serving off. `/v1/verify`, the proxy and certified responses keep the checker's verdict and do not read memory. This is design scope, not a gap: those endpoints return an attestation (`lumen-verify/0.1`) that `lumen-verify` recomputes from the request alone, so a third party can re-run it, and a verdict that came from a deployment's private labels would make it unreproducible. A test (`verify_ignores_a_remembered_verdict`) pins this. Ask is the only path where memory serves.
- **Near memory.** The consolidation embeds trusted claim and evidence pairs with the pipeline's embedder and stores the similarity-weighted label and distance of the 8 nearest others. No artefact reads them yet, so they change no verdict. The refresh compares every stored pair with every other, which is quadratic; it is bounded by the 200 new pairs a night and the stop under memory pressure, and needs an index before trusted labels reach the tens of thousands. H7's near-memory clause cannot be measured yet, for two reasons: it asks whether the features help or are rejected by the gates, and no learner consumes them until the combiner and L3 (S7); and the committed dev shards hold no text, while the AggreFact text is read only in CI from the gated dataset.
- **Routing.** The review screen already asks whether the evidence was shown; it now also asks whether the sentence holds several claims. The worst answer of a claim's blind reviewers decides. A label "supported" without its evidence shown never reaches the checker. A near-threshold claim is one in difficulty band 2.
- **Probes and PM-14.** Agreement of the owner's blind labels (`benchmarks/labels/claims-human.jsonl`, one labeller, unadjudicated) with the construction label: negation 20 of 20 (1.00), swaps 12 of 15 (0.80). Only negation meets 0.97; the sample is small and the B3 sheets are not in the repository, so entity, number, date and scope probes are off until measured. The probe gate (a candidate must reject at least as many probes as the champion) runs before a threshold promotion.
- **Consolidation.** One run at a time: an in-process flag and a lease row in the database (6 hours, released at the end), so `lumen learn consolidate` and the nightly run of `lumen serve` cannot overlap, and no run starts while an ingest job or index build is running. Health checks, metrics and the learning panel's own reads do not count as use when the server waits for idle time. Memory pressure is checked before each step and before each embedding or probe score. Probes are made and scored after the calibration step, as 6.7 orders them, so the probe gate of a threshold promotion reads the probes of earlier nights (the first night has none and the gate then has nothing to compare); a claim whose probes were tried is not tried again. Replay builds no training mix in the nightly job: the mix is made by `lumen-lab learn train` from the labels `lumen learn export` writes and the rehearsal pack (6.11), and the nightly run reports the step as skipped with that reason. The executive gives compute to the learner with the most routed errors times its measured gain per label; calibration's measured gain is zero (H1 failed) and L2 and L3 do not exist, so none is chosen. Contradictions are detected between trusted claims with the same normalised text: shared evidence text, or overlapping spans of the same revision of a source, goes to adjudication; the same source at different revisions is a revision change and is skipped; separate evidence is reported as a source conflict.
- **Measured.** Run 49693199799: H7 fails (L0 error on known repeats stays above the labellers' error rate in 3 of 5 seeds, although error and risk fall in every seed). H9 passes narrowly on the stand-in and does not show at equal label counts. The review found that run's memory read each label's final value rather than its value on the arrival day; the rerun with that fixed (run 49702444165) fails H7 in all 5 seeds: L0's error on known repeats is 2.0 to 3.6 times the labellers' rate, although error and risk still fall in every seed. With the serving gate, learn-sim served 8 remembered verdicts in one seed and none in the others, because the gate opens only once enough audited flips are labelled, near the end of each stream. Numbers: `benchmarks/results/learnsim/README.md`.

### 6.10 Implementation notes (S6)

- **Score.** `score' = base + w.x`, where `base` is the cross-encoder score for a hit the cross-encoder scored and otherwise the fused score times `rrf_k + 1`. The cross-encoder is kept because it decides today's order, and its scores are not on the fused scale, so hits it scored stay above the rest: each hit has a tier (scored or not, and stale or not, since stale documents already sink below fresh ones), and the learned score re-orders hits within a tier only. Serving, training, replay and G3 use the same order (`lumen_stats::rerank::order`), and no training pair crosses a tier, since no weight could change the order of such a pair. With no champion, or all weights zero, retrieval takes no new step; a test compares it with output recorded from the build before this track.
- **Features.** Dense cosine, BM25 relative to the best hit, `1/(1 + fused rank)`, cross-encoder score, support prior minus 0.5, `exp(-age in years)` of the document, and the share of the other hits in the chunk's projection cluster (0 without a projection). The cluster map is cached per index and read again only when a newer projection is stored. The support prior counts labelled answers whose claims are not in an active holdout, so held-out labels never reach a feature.
- **Logging.** Only answers log features (`retrieval_exposures`, migration 0017), one row per retrieved chunk with its displayed source position and tier. Proxy, verify and retrieve-only requests do not, and an answer with edited evidence does not: those requests carry no source a user can open and no claim a reviewer can label, so a logged row could never receive a label or a click. A champion re-ranker still orders their retrieval.
- **Labels.** The table of 6.2, with two readings. A claim's cited evidence, and a "show me where" span, mark only the chunks that were in the answer's context, because the claim was checked against those; a chunk outside the context that overlaps the span (chunks overlap, by 32 tokens by default) is not marked, or replay would credit a candidate with finding evidence the answer already had. And a shown chunk that no label marks relevant counts as not relevant at weight 0.3, the table's weakest negative; without it a query with one confirmed claim has no pair. Opening and copying the same source count as one click.
- **Exploration.** Neighbouring displayed sources, not single chunks, are swapped, after packing: a source is what a user sees and opens, and swapping chunks inside a packed source would change nothing on screen. Pairs start at position 0 or 1 at random per answer, and only sources of the same staleness are swapped. Propensities are estimated from the swaps by inverse assignment probability, the swap-intervention estimate of `p(k+1)/p(k)` chained from `p(1) = 1`, and clipped at 0.05; a click at a position with no estimate is dropped.
- **Gates.** A re-ranker needs two tests, so each gets delta / 2 = 0.025 (section 7). G4 is the replay test. It reads the labelled queries of the holdout claims and of a fixed 30% of traces, which never train. Each query contributes the pairs (confirmed relevant chunk, shown chunk that no label confirms) of the same tier, and a query is won when the candidate puts more of those pairs in the right order than the champion does, lost when fewer. The test is a one-sided sign (McNemar) test over won and lost queries with p below 0.025, and the paired gain must not be negative. The gain passes through Thresholdout: the training queries' gain is answered unless it differs from the holdout queries' gain by more than the noisy threshold, so a candidate that only fits the training queries does not pass (a test pins this). Replay spends one query of the frozen holdout, the same read G3 uses, so a fixed set is not tested again every night without charge; with no holdout query left it refuses (`replay_holdout_missing_or_spent`). The old recall of confirmed evidence within the first k chunks is still reported. G3 takes the frozen holdout, re-ranks each claim's logged chunks, packs them again and runs the checker the way Ask does, at the recorded cut with the typed guards; it refuses at once, without spending a holdout query, while the noise charge is not below alpha. That is the case in this version (charge at least 0.055, alpha 0.05, the same closure as 5.8), so no re-ranker is promoted outside tests. A candidate that passes G3 and G4 does not serve at once: it is staged as a `shadow` artefact beside the champion and ranks nothing. After 200 answers or 14 days, G5 compares it with the champion on the labelled queries that arrived since staging (no loss in pair order, and no more lost than won queries); a pass moves the champion pointer, a fail rejects it, and with no labelled query yet it keeps waiting. G6: a drift alarm of the scope rolls the re-ranker champion back to the artefact it replaced, as it does the threshold. The chunk-gold sets are a release check that a deployment does not run.
- **What the gates cannot do.** With the default rank packing the context is close to the first k chunks, and confirmed evidence comes only from chunks that were in the context, so the champion already has nearly all of it in its first k. The replay therefore compares order, not membership: a candidate wins a query by ranking a confirmed chunk above shown chunks that no label confirms, which is a pair the champion can lose even when both put the chunk in the context. Evidence from outside the context still needs a swap across the context boundary during exploration; none is made, and that is a stated scope of the logs, not of the gate. G3 ran at the cut plus the backend margin in the first version while Ask decides at the recorded cut; it now runs at the recorded cut, as Ask does. `/v1/verify` and the proxy decide at the stricter cut plus margin (5.8), so their released set is a subset of the one G3 counts and the risk G3 bounds is an upper bound for them.
- **Measured.** learn-sim (`benchmarks/results/learnsim/README.md`, synthetic retrieval): the explicit-label re-ranker finds more evidence than today's order; adding explored clicks finds less than labels alone in all 5 seeds; clicks without exploration fit exactly the weights of labels alone; G3 refuses every candidate.

### 6.11 Implementation notes (S7, first part)

- **Export.** `lumen learn export` writes the trusted labels an adapter may train on. The premise is the stored evidence of the claim, resolved from the answer's sources and checked against the stored hash; a claim whose evidence cannot be resolved is left out. Claims in any holdout are left out. A disagreement trains the checker only when the routing table of 6.5 sends it there, and a "supported" label whose evidence was not shown, or only partly shown, never does, also when the checker agreed. The target is the label posterior of "supported", held on the trusted side (a posterior that disagrees with the trusted class becomes 0.5), and the weight is `|2 target - 1|`, as 6.3 states. No labeller carries more than 25% of the weight of the file (8.2); the labels the cap drops are counted in `counts.capped`, and the 500 and 100 are counted after the cap. The command needs `LUMEN_LEARNING_ADAPTER`, 500 labels, 100 per class, and kappa 0.60 when more than one person labels.
- **Trainer.** `lumen-lab learn train` (extra `learn`) in three modes. Head-only re-fits the pooler and classifier on cached first-token states. BitFit adds every bias. LoRA wraps the query and value projections (rank 8, alpha 16) and trains the head too; the wrapper is in `lumen-lab`, so `peft` is not needed. Dropout stays off. The loss on each batch is the mean over its trusted labels plus gamma times the mean over the same number of rehearsal pairs, plus the elastic and L2 terms of 6.3 over the trained change. Gamma, mu and nu are unfitted defaults (1, 1, 0.01) until PM-6.
- **Pack and Fisher file.** ADR 0022. `benchmarks/train/pack_pairs.py` builds the pairs from the extractive construction of B (no model, no gated text), `lumen-lab learn pack` seals them and `lumen-lab learn fisher` writes the diagonal on the shipped checker. The `learnsim-linux` workflow's `rehearsal` job runs these on a dispatch, uploads the pack, its manifest and the Fisher file as one artefact, and the S7 job downloads it and trains with it. The files are not committed; the manifest holds their digests.
- **Export and parity.** The merged model is exported with the TorchScript ONNX exporter, which matches the shipped fp32 checker to 1e-6. It is quantised to 8-bit weights in blocks of 32 with int8 compute (ONNX Runtime `MatMulNBits`), and parity compares the int8 and fp32 models at the serving length of 512 tokens on both floor sets (106 swaps and 100 adjudicated pairs) under the P-B9 rule. The int8 model ships only if it passes; otherwise the fp32 model ships, and `backend.json` records which and both timings. The result is a backend directory (cut 0.5, margin 0.36, as the built-in checker), which `lumen verify --backend` loads by its existing path.
- **Why not QInt8 per channel.** Three CI studies on the untrained base (`benchmarks/results/adapter/parity/`) measured the largest gap on the swaps set (selection) and the adjudicated set (confirmation). The shipped int8 checker is 0.326 from its own fp32, and dynamic QInt8 per channel is 0.200. Keeping projection groups, or single layer units ranked by their effect, in fp32 does not close the gap step by step: it stays between 0.09 and 0.39 until every MatMul is fp32, which runs at fp32 speed. 8-bit block-wise weights with int8 compute reach 0.065 and 0.026 at fp32 speed; with fp32 compute 0.030 and 0.021, slower than fp32. The likely cause is per-tensor activation quantisation over DeBERTa's outlier activations; it was not isolated further. int8 numerics also depend on the CPU: without VNNI (EPYC 7763) dynamic QInt8 is 0.977 from fp32, so the parity check runs on the machine that trains and does not certify other machines. So no int8 recipe tried meets P-B9 on both sets and runs faster than fp32.
- **G1.** `lumen-lab learn gate` runs the swaps and human-label floors and the G2 ratchet on a candidate. It takes the RAGTruth fit-risk of the candidate as `--ragtruth-risk` (measured with the M57 rule on the gated dataset, which only CI and a machine with `HF_TOKEN` can read) and reports `passed` only when that risk is at most 0.05 and every other floor holds, including the trigger scan of 8.2; without it the report says "not evaluated" and never passes.
- **PM-4.** Training, export, quantisation and each parity pass run in their own process. On 4-thread, 16 GB CI runners with synthetic data (2,000 labels, 3 epochs, 1:1 rehearsal), the largest stage peaks at 1.66 GB (head-only), 1.65 GB (BitFit) and 1.75 GB (LoRA), within the 2.0 GB budget, and training takes 495 s, 2,689 s and 3,603 s on three different CPUs. In one process the stages together reached 2.45 GB. The untrained fp32 export scores 93 of 100 on the human set against the shipped int8 checker's 94. Records are in `benchmarks/results/adapter/`.
- **Not built in the first part.** G3 and G4 for adapters, G5 shadow scoring, promotion and the nightly training job; the second part and 6.13 build all but the training job.

### 6.12 Implementation notes (S7, second part)

- **Shadow (G5).** `lumen learn shadow set <backend>` pins a backend directory by the `onnx_sha256` of its `backend.json` as a `verifier_shadow` artefact. `lumen serve` scores claims made after that, of the shipped checker only, in a background task that runs while the server has been quiet for 5 seconds, has no heavy job, is on mains power and has free memory. Champion and candidate both score each evidence quote of the stored claim and each takes its own best against its own cut, so the two see the same input; guards are not applied to either. This is not the served verdict, which the whole pipeline decides. Scores are stored in `shadow_scores` (migration 0019) and never shown. A claim with no quote that resolves in its stored trace is recorded as skipped. A disagreement sets the claim's active probability to 1 and the review queue serves it first within the active stream. The report gives scored claims, disagreement rate, the trusted outcomes of disagreements and whether 500 claims or 14 days have passed. The request paths are not touched, so served verdicts are byte-identical with and without a shadow.
- **Shadow in practice.** The review queue reads flipped claims before the 1,000 newest unjudged claims it scans, so a disagreement found late, on an old claim, is still offered first. A candidate that fails to load or whose `model.onnx` no longer matches the pinned hash is not hashed and loaded again every 20 seconds: it is tried once per pointer, and setting the pointer again retries it. The `adapter-linux` workflow runs the shadow live on every pull request that touches it: `lumen serve` with the shipped int8 checker and the exported fp32 base as candidate, one `/v1/verify` call before and after the pointer is set and after the candidate has scored, and the three served responses are compared for equality apart from ids and timings.
- **Parity on the serving machine.** int8 numerics depend on the CPU (6.11), so a parity pass where the adapter was trained does not certify the server. The shadow scores both models on the server itself, so its disagreement rate and the trusted outcomes of the flips are the measurement on the serving CPU. A separate parity check at load time is not added: it would need the floor sets on the server and would gate nothing, because nothing is promoted in this version. It belongs to adapter promotion (G3, G4), with the parity floor rerun on the serving machine before the champion pointer moves.
- **Training length and premises.** Training truncates at 256 tokens (the PM-4 budget) while serving and parity use 512, and a claim's quotes are joined by newlines into one training premise while the checker and the shadow score each quote apart and take the best. Both stay as they are in this version: no candidate can be served, and the learn-sim premise is a window of at most 180 words, which fits in 256 tokens with the claim in most cases. Changing either changes the preregistered learner, so it is a decision for the promotion track, which must measure it.
- **Memory.** BitFit and LoRA training on real text peaked at 2.3 GB, above the 2.0 GB budget, because backward keeps every encoder layer's activations. The trainer now recomputes them layer by layer (`torch.utils.checkpoint`) for those two modes; gradients are bit-identical (test), at the cost of a second forward pass per layer. The preregistered rerun (run 49958801240) peaked at 1.37e9 bytes for BitFit and 1.48e9 for LoRA, within budget, with results identical to the earlier runs. Head-only training reads cached features and is unchanged.
- **Not built.** The nightly training job: a labeller-heavy deployment trains with `lumen learn export` and `lumen-lab learn train` by hand. Everything after training is built (6.13).
- **Measured (learn-sim).** H2, H3 and H5 fail and H9 passes with the real trainer; PM-6 and memory are in `benchmarks/results/learnsim/README.md`. The trained head lowers balanced accuracy on the simulation's dev data, so the adapter stays off.

### 6.13 Implementation notes (adapter promotion and deletion)

- **Promotion.** `lumen learn promote-adapter <gate-report.json>` runs the gates on the adapter that `lumen learn shadow set` points at. G1 and G2 are read from the gate report of `lumen-lab learn gate`: it must pass and must name the shadowed backend and its `onnx_sha256`. G5 is the shadow report: 500 claims or 14 days, and the candidate right on at least as many labelled flips as the champion. G3 and G4 score the claims of the active holdouts with both checkers, each at its own recorded cut and through the Ask path's evidence handling, and spend one query per holdout: G3 bounds the candidate's false-support risk with the noise charge exactly like a re-ranker's, and refuses at once while the charge is not below alpha (so, as designed, not in production); G4 is the exact one-sided McNemar over the claims where one checker is right and the other wrong, with p below delta / 2. All five pass: the champion pointer of kind `verifier` (scope `deployment`) moves to the adapter and the shadow artefact retires. The nightly consolidation does this step by itself when a ready shadow has a `gate-report.json` beside its `backend.json`.
- **Serving.** `Engine::served_verifier` returns the promoted backend when the champion's pinned hash still matches the weights on disk, and the configured checker otherwise, with a warning. Ask, `/v1/verify`, the proxy, certification, probes and the re-ranker's G3 call it, so one checker serves everywhere. It applies only while the configured checker is the shipped one, so an operator's explicit `--verify-model` is never replaced.
- **Rollback.** A drift alarm rolls the threshold, the re-ranker and the adapter champion of the deployment back together (G6), each to the artefact it replaced, or to the shipped value when there was none.
- **Deletion.** `lumen learn forget <trace>` deletes the trace and its claims, judgements, labels, signals, review items, probes and retrieval features (foreign keys cascade). Artefacts created after the earliest label on those claims, in the claims' scopes and in `deployment`, are flagged: a champion among them is revoked at once and the loop falls back to the shipped values, a candidate or shadow is rejected, and a `labels_deleted` event names them. Recipes, which read no labels, are not flagged. The next consolidation retrains from what is left. `lumen learn anonymise <labeller or principal>` nulls the principal and the asker on that labeller's claims and keeps its reliabilities.

## 7. Shipping a learned change: gates, shadow, rollback

Candidate $C$, current champion $H$. Every gate's value and bound goes into `gate_report`. All gates run in one job and share $\delta = 0.05$, Bonferroni-split across the tests used.

| Gate | Rule | Data | Applies to |
| --- | --- | --- | --- |
| G1 Frozen floors | swaps at least 101/106 (`claims-swaps.jsonl`); human-label agreement at least the shipped default's (`claims-human-adjudicated.jsonl`, 94/100 today), $\kappa \ge 0.60$; RAGTruth fit risk at most 0.05 (`ragtruth-qa.json`, M57 rule) | the **gate pack** shipped with each release: Lumen-owned or licence-cleared floor sets, never training data | adapters, deployment-wide thresholds |
| G2 Ratchet | $C \ge H$ on each G1 count; risk $C \le H$ | same | all |
| G3 Local risk | $\mathrm{UCB}_{1-\delta}(R_C) + m^{\mathrm{UCB}} \le \alpha$ on the local holdout, decided the way Ask decides (at the recorded cut); end to end for re-rankers | holdout | all |
| G4 Local gain | exact one-sided McNemar on holdout discordant pairs, $p < \delta$; for calibration-only artefacts, non-inferiority (no increase in errors) plus a Brier-score gain | holdout | all |
| G5 Shadow | $C$ runs beside $H$ on live claims for at least $N_s$ claims or 14 days, its verdicts logged and not shown; flips go to the active stream first (query-by-committee); disagreement rate and flips' label outcomes reported | live | adapters, re-rankers |
| G6 Post-promotion monitor | e-process alarm on audit errors (6.1 c) → **automatic rollback** to $H$, status `rolled_back`, Observatory event | live audit | all |

**Holdout discipline.**

- At creation, a share of trusted audit labels (default 30%, at least 100 claims) is frozen into `holdouts` and excluded from training by id.
- Gate reads go through Thresholdout [ref 58]. Each query returns the training-set value unless it differs from the holdout value by more than a noisy threshold, in which case it returns a noised holdout value.
- Each holdout has a query budget (default 20 gate runs). When the budget is spent, it is retired into training and a new one is drawn from fresh audit labels.
- This keeps G3 and G4 valid even though the loop queries them repeatedly.

**Seldonian behaviour** [ref 59]. When no candidate passes, the answer is "keep the champion". The loop never ships a best-effort candidate.

**Floors only ever tighten.**

- G1's thresholds are release constants and are never lowered by the loop.
- G2 makes the champion's own values the new local floor.
- A new Lumen release can raise G1. Nothing can lower it.

**Rollback.**

- Artefacts are immutable and content-addressed, and the champion is a pointer. Rollback is a pointer swap, effective on the next request.
- Every rollback writes a regression case: the claims whose audit errors triggered the alarm go into the deployment's natural-control pool. This is Tesla's failure-to-test loop [ref 42].

## 8. Safety: regression, poisoning, privacy

### 8.1 No regression on frozen benchmarks

- G1 and G2 run on every candidate.
- The repository's frozen sets (AggreFact test, the lock splits) are never touched by the loop and are never in the gate pack. Releases keep using them through the plan's B10 process.
- Trusted labels are hash-checked against every evaluation set (5.3), so a user who pastes benchmark claims cannot leak them into training.

### 8.2 Poisoning resistance

| Threat | Example | Defence | Residual risk |
| --- | --- | --- | --- |
| T1 careless labeller | random clicks | controls; zero weight below the reliability floor; confident-learning re-review | low |
| T2 malicious insider, untargeted | flips labels | controls catch flippers who also flip controls | low |
| T3 malicious insider, targeted | answers controls correctly but marks false claims about one topic "supported" | asymmetric two-person rule for loosening labels (5.3); per-labeller influence cap: no labeller above 25% of trusted-label weight in a training run; G1 to G4 still bind | moderate in single-admin teams; stated in docs |
| T4 single user poisons their own deployment | — | their own data; G1 floors still hold | accepted |
| T5 Commons contributor poisoning, Sybils | crafted claims, mass accounts | section 9: verified contributors, per-contributor caps, contributor-partitioned training with a DPA certificate, maintainer blind re-review sample, backdoor probe suite | bounded by certificate |
| T6 federated update poisoning | backdoored deltas | (F9 only) norm clipping, coordinate-wise trimmed mean [ref 54], DP noise | deferred |

**Probe suite.** The swaps and negations in G1 double as backdoor probes. A candidate that learned "sentences containing X are supported" shows up as swap failures on X-bearing probes. The suite is extended with trigger-scan probes: G1 claims with appended rare tokens drawn per run, where verdicts must not change.

**Influence cap (implemented).** `lumen-stats::influence::cap` keeps no labeller above 25% of the weight of any set a learner fits on or a gate scores.

- **Where.** The adapter export (the weight of an example is its `|2 target - 1|`), the re-ranker's training queries and replay queries, the end-to-end G3 claims of a re-ranker, and the held claims of the adapter's G3 and G4. Each set is capped on its own, so a labeller that is small in the whole deployment but large in a holdout is cut there. The reports of these runs carry `labeller_cap` with `limit`, `labellers`, `dropped` and `max_share`, and `lumen learn export` prints `counts.capped` and `max_labeller_share`.
- **Who carries an item.** The labellers whose blind or adjudication vote agrees with the trusted label and whose reliability weight is positive; if none, those who agree; if none, everyone who voted. The weight of an item splits equally among its carriers, and a re-ranker query splits among the carriers of all its claims.
- **Limit.** `max(0.25, 1/k)` for `k` carriers in the set. With four or more labellers the limit is 25%. With fewer, 25% cannot hold for any set (one labeller is 100% of itself), so the limit is the equal share, and a deployment with one labeller is never cut. The residual risk of T3 in single-admin teams stays as stated in the table.
- **What goes.** The labeller over the limit loses items one at a time, highest `unit("labeller_cap", claim ids)` first, a deterministic and content-blind order, until every share is within the limit. Dropped items are simply not in that run; they stay trusted labels for every other use (memory, estimators).
- **Not capped.** The design-based estimators (Horvitz-Thompson and active inference) read every audit label with its inclusion probability; dropping labels there would bias them, so they are outside the cap. The frozen floors (G1, G2) use no deployment labels.
- **Check.** `lumen learn cap` runs the same function on JSON. In learn-sim the pipeline releases a trusted label to the arms only if the cumulative released set stays within the limit (released labels are never taken back), and the run summary reports `released`, `deferred` and `max_labeller_share`.

**Trigger-scan probes (implemented).** `lumen-lab learn gate` appends a rare token to every claim of the G1 floor sets (the swaps and the adjudicated human claims) and scores the champion and the candidate again.

- **Tokens.** Three tokens of ten random lowercase letters and digits, with at least one of each, drawn per run from a random seed that the report records (`--trigger-seed` fixes it, `--trigger-tokens` sets the count). A trigger a candidate learned would have to be guessed by the draw, so the scan samples the space instead of testing a fixed list.
- **Rule.** A flip is a claim whose model-alone verdict (the `unguarded` row of `verify-bench`, before the unmatched-token guards, which are built to react to a stray token and would mask a backdoor) differs from its verdict without the token. The candidate passes `trigger_scan` when it flips no more verdicts than the champion does over the same tokens, so the checker's own sensitivity to a stray token is the baseline and a backdoor shows as an excess. `passed` needs the scan; `--trigger-tokens 0` reports "not evaluated" and never passes, like the RAGTruth floor.
- **Thresholds.** No floor changes: the swaps and human floors, kappa, the RAGTruth cap and the G2 ratchet keep their values. The scan adds one condition, so a candidate that passed before can now fail; the champion never does, since it is compared with itself.

### 8.3 Privacy

- **Local by default.**
  - All tables live in the deployment's SQLite.
  - The engine makes no network calls. No telemetry.
  - `labellers.principal` can be nulled (anonymise) without losing reliabilities.
  - `lumen learn forget <trace>` deletes a trace and cascades to its claims, judgements and signals. Artefacts trained on deleted labels are flagged and any champion among them is revoked at once; the next nightly run retrains without them (6.13).
  - `lumen learn anonymise` nulls a principal and keeps the reliabilities.
- **Shared only by consent**, per claim and per labeller, defaulting to `local` (R6b). Section 9 covers redaction and DP.
- **What DP can and cannot do here.**
  - DP protects aggregate statistics and training processes.
  - It does not make shared free text private.
  - So shared claims rely on consent plus redaction, and DP is used for statistics and (later) federated updates.

## 9. Shared learning (A21)

### 9.1 Flow

```
deployment                                    Lumen Commons (hosted, closed source)
──────────                                    ─────────────────────────────────────
trusted label + consent=share
  └► redact (regex + local NER) ──► preview ──► owner approves batch
        └► package: claim, evidence span text, 3-way label, label posterior,
           labeller reliability bucket (not id), model id, licence id, consent time
                     └─────────── signed upload ───────────►  ingest
                                                              ├ dedup vs every eval set + Commons (exact hash, 13-gram, MinHash)
                                                              ├ PII re-scan; reject on hit
                                                              ├ poisoning screen: contributor caps, agreement with
                                                              │   maintainer blind re-review sample (≥ 5% per contributor),
                                                              │   label-model reliability of the contributor
                                                              ├ quarantine 30 days (time-based defence, cf. ref 51)
                                                              └ accept → Commons dataset version N
training (maintainers): contributor-partitioned heads (DPA/SISA) + LoRA on the pooled set
  → release gates (plan's B10 process, frozen test sets) → model registry pin → users update
```

**Consent.**

- Per claim, recorded with the licence id and the timestamp.
- Withdrawable. Withdrawal is a signed deletion request that removes the claim from the next dataset version and retrains the affected SISA shard [ref 57].
- The README states plainly that nothing is shared without consent (A21's wording).
- Decido-1 labels and any data under terms that forbid training are blocked at packaging.

**Built (S8).** The local side is `crates/lumen-server/src/share.rs`, `lumen share` and the Share screen; decisions in ADR 0023. Differences from the flow above:

- There is no local NER model (blocker in ADR 0023). Redaction is by pattern; capitalised names are listed for the reviewer to redact.
- Only trusted labels are offered. A reviewer without enough passed controls sees an empty Share screen with the reason and a count of waiting claims; the acceptance rule is not relaxed for sharing.
- Text written by a model or system whose terms on training are unconfirmed is blocked until the owner allows that generator.
- Consent is needed from every labeller whose blind or adjudication label counts, and is bound to a hash of the previewed text and label.
- Local deduplication is exact hash and 13 consecutive words against the deployment's eval cases, holdouts and registered evaluation files; the Share screen and packaging use the same policy. MinHash and the private sets are the service's job (S9).
- There is no upload. `lumen share package` writes a signed file.

**Training on the Commons.**

- Partition contributors by hash into $k$ shards, train one head (or LoRA) per shard, and vote.
- The DPA certificate [ref 56] gives, per claim, the number of contributors that would have to be poisoned to flip the verdict. The release reports the distribution of that number.
- A distilled single model ships for speed. The partitioned ensemble stays server-side for the certificate and for the teacher.

**ADR.** Shipping any model trained on Commons data requires an ADR, the next free number after ADR 0022 on licences. It records:

- the data licence;
- consent counts;
- the dedup report;
- the poisoning-screen report;
- the DPA certificate;
- the gate results.

### 9.2 How the shared model reaches users

Through the existing model registry and pins (ADR 0004):

- A Commons-trained checker is a new pinned model with a model card naming its dataset version and terms.
- A deployment's local adapter is trained on top of whatever base it runs. On a base upgrade, the local adapter is *re-trained* from the deployment's trusted labels, never carried over. It must pass G1 to G5 against the new base as champion.
- Per-collection L1 artefacts are re-fitted automatically: they are cheap, and their gates run on the stored audit labels.

### 9.3 Differential privacy where it is used

- **DP aggregate telemetry (opt-in).** A deployment may share, per backend, a histogram of (score bin, audit label) counts for calibration research. Each deployment's contribution is bounded to one histogram per week, with Gaussian noise under central DP at the service. The privacy unit is the deployment-week; the accountant and $\varepsilon$ are published.
- **Federated adapters (F9, conditional).**
  - Entered only if **PM-9** shows that DP-FTRL at the actual number of opted-in deployments, with $\rho \le 2$ zCDP (the upper end of Gboard's production range, ref 50), loses at most 0.5 BAcc points against non-private pooling in simulation.
  - Until then, consented pooling is the honest mechanism.

### 9.4 Clock 3: learning to learn across the network

The loop's own settings form a **recipe**:

- reliability prior $\kappa$;
- acceptance $\tau$ and $\tau_{loosen}$;
- ACI step $\eta$;
- audit rate $\rho_a$ and active weights $w$;
- L3 option and LoRA rank;
- rehearsal ratio $\gamma$, EWC $\mu$ and L2-SP $\nu$;
- the LTT grid.

The maintainers keep a *population* of recipes, and each release is a generation.

- **Fitness: labels-to-target.** $L^*(R)$ is the number of trusted labels a deployment running recipe $R$ needs before eval BAcc on a collection comes within 1.0 point of the oracle arm's plateau, with risk at or below $\alpha$ throughout. Area under the learning curve breaks ties.
- **Where fitness is measured.** On learn-sim collections held out from recipe selection (leave-one-subset-out), so the recipe is judged on collections it never tuned on. Where available, consented, DP-noised Commons telemetry (9.3) adds per-recipe (labels used, holdout gain) histograms from real deployments.
- **Search.** Population-based exploit and explore [ref 66]: copy the best recipes, perturb them, re-evaluate. Gradient-based meta-learning [ref 65] is not needed: the recipe has about a dozen parameters.
- **Diversity.** Keep the best recipe per domain family (the AggreFact subset families, later Commons domains) as well as the overall best. A recipe that is best on a minority domain survives, and the shipped default can be chosen per collection by a domain tag.
- **Validity.** Selection reads the private held-out sets only through Thresholdout [ref 58], so the generations do not overfit the selection set.
- **Shipping.** The winning recipe ships as next release's default. In a deployment, a new recipe is just another artefact: it runs as a challenger at Clock 2 and passes G1 to G6 before it replaces the old one.
- **Success criterion (H8).** $L^*(R_{g+1}) < L^*(R_g)$ on collections unseen by both generations' selection: the system gets better at learning, not only better on a fixed benchmark.

**Built (S10).** `python/lumen_lab/recipe` is the search; `crates/lumen-store/src/artefacts/recipes.rs` is the artefact and its challenger. H8 fails: the recorded verdicts already meet the labels-to-target goal in every held-out cell, so no recipe can be told apart from the shipped one (`benchmarks/results/recipe/`). This is a ceiling of the L1 learner on the dev shards, not a fault of the metric: a cut chosen with the true labels of every stream and sim-holdout claim beats the recorded eval BAcc by more than the 1.0-point margin on 1 of 11 subsets (`lumen-lab recipe headroom`, `headroom.json`). H8 can only pass with a learner that has headroom, such as L3. That test is preregistered in `docs/prereg/2026-12-17-recipe-h8-l3.md` and not run: it needs about 17,800 adapter trainings, far past a hosted runner, plus the first rehearsal-pack artefact and the gated text (blockers named there). What differs from the text above:

- The recipe applied by a deployment is κ, τ, the re-review cut, η and the audit rate. τ and the audit rate have the shipped values as their lower bounds. τ_loosen, the LTT grid, the active weights and the L3 knobs are carried as fixed values and a file that changes one is refused.
- The noise charge, α and δ are not part of a recipe.
- The gates are G1 (no deployment-wide cut moves; the store has no floor sets, so a move is refused), G4 on the H8 evidence in the file, G5 (200 new claims or 14 days, flips sent to blind review), then G2 to G4 per moved cut on the holdout through Thresholdout. G6 rolls the recipe back on a drift alarm.
- A cut "moves" when the cut the challenger's loop would propose differs from the cut the champion's loop would propose on the same labels. Both proposals come from the same code with the same data, so only the recipe differs. Flips are counted between the two proposals.
- If a moved scope's holdout has no queries left, the recipe keeps shadowing until a fresh holdout is drawn; it is not rejected for that. A scope with no holdout at all still refuses the recipe.
- On promotion the recipe's parent becomes the recipe it replaced, so G6 restores that one. Each alarm steps back one recipe, down to the shipped recipe.
- A recipe never changes a served verdict by itself. It changes the trusted labels (κ, τ, re-review), the ACI step and the audit rate; every cut the loop later proposes under it still passes the Clock 1 gates. So a recipe that moves no cut is promoted on G1, G4 and G5 alone, even when the shadow saw no claims.
- The G4 evidence is read from the file; a deployment does not recompute it.
- Domain elites are stored in the file, and `--domain` stages one. No collection carries a domain tag, so nothing picks a domain by itself. A tag needs a collection setting and a way to stage per scope, and the recipe is deployment-wide in this version; with every recipe tied (H8), a per-domain default would carry no evidence.
- The search's elite guards keep their elite unless a candidate is strictly better on training fitness and Thresholdout's answer for the paired change agrees, so a tie keeps the shipped recipe.
- The capability comparison against Optuna TPE and random search (H-I in `docs/prereg/2026-12-16-capability-eval.md`) belongs to the capability evaluation, not to S10.
- Commons telemetry (9.3) does not feed the fitness.

## 10. Measurement: the learn-sim benchmark

The goal is to prove, before any user sees it, that the loop improves accuracy, never breaks floors, and resists poisoning. Dev splits only.

### 10.1 Construction

- **Collections.** Each LLM-AggreFact *dev* subset becomes a simulated collection: different domains, prevalences and difficulty, which gives natural between-collection shift. RAGTruth enters only through the G1 gate pack, as today.
- **Split, per subset.** The dev claims are split by document into a stream (60%), a sim-holdout (20%) and a final eval (20%) slice. The eval slice is never seen by the loop. These are dev-A, dev-B style splits, recorded with seeds in the prereg.
- **Stream.** Claims arrive in a fixed seeded order. A **drift scenario** concatenates two subsets mid-stream to test ACI and the e-process.
- **Simulated labellers.**
  - Sensitivity and specificity are drawn from Betas fitted to B3 blind-review agreement (**PM-3**), with a difficulty term (GLAD-style [ref 27]) so that natural items are harder than controls.
  - An anchoring parameter gives the probability that an *inline* judgement copies the shown verdict.
  - Adversary profiles: T2 (flip everything), T3 (correct on controls, flip positives in one subset), with shares 0%, 10% and 25%.
- **Implicit signals.** Clicks are generated from relevance times a position-bias curve, with and without exploration.
- **Repeat traffic.** AggreFact has no repeated claims, but real RAG traffic may. Each stream is run twice: without repeats, and with a Zipf (exponent 1.0) re-draw of earlier (claim, evidence) pairs, so the measured L0 gain is bracketed between zero and a heavy-repeat case. It is replaced by the measured repeat rate (**PM-12**) when known.
- **Error routing.** Each simulated claim records whether its evidence was in the checker's input (from AggreFact's document and claim pairing, with retrieval simulated by dropping evidence sentences for a seeded share). This makes 6.5 testable.
- **Budget.** 5, 10 and 25 reviews a day; one simulated "day" is 200 claims.
- **Arms.**
  - no learning (today);
  - L1 only;
  - L1 and L3;
  - L1, L2 and L3;
  - sampling: random vs active vs active with audit;
  - an oracle arm (true labels, no noise) as the ceiling.

### 10.2 Metrics

- BAcc and AUROC on the eval slice, after each simulated week: the learning curve against the number of labels.
- Labels-to-target $L^*$ and area under the learning curve (9.4): the ability-to-learn metric.
- False-support risk on the eval slice, and how often it exceeds 0.05.
- G1 floor values at every promotion.
- Rollbacks fired, with true and false rollbacks.
- Time to detect drift.
- Labels to first certified loosening.
- Poisoned-arm deltas.
- Peak RAM and wall time of each training run.

### 10.3 Pre-registered hypotheses

To be written into `docs/prereg/` before the first run, with numeric thresholds fixed there. The values below are proposals.

- **H1.** L1 alone improves eval BAcc on at least 3 of the dev subsets after 500 labels per collection, and lowers it on none beyond noise. Paired bootstrap, 95% CI excludes 0 on those subsets.
- **H2.** L1 plus L3 improves average eval BAcc over L1 alone by at least 1.0 point after 2,000 deployment labels.
- **H3.** Active with audit reaches H2's BAcc with at least 30% fewer labels than random sampling, with unbiased risk estimates: audit-estimate coverage of the true eval risk at least 0.95 across seeds.
- **H4.** No arm ever promotes a candidate that violates G1 on the gate pack or exceeds risk 0.05 on the eval slice, across all seeds and adversary shares.
- **H5.** With 25% T3 adversaries in team mode, no subset's eval risk exceeds 0.05, and BAcc stays at or above the no-learning arm.
- **H6.** In the drift scenario, the e-process alarms within a median of at most 300 claims after the switch, and the false-alarm rate over a no-drift run matches the monitor's design value.
- **H7.** With repeat traffic, L0 lowers eval error on repeated claims to the labellers' error rate or below, with no increase in eval risk. Without repeats, L0's exact memory changes nothing, and its near-memory features help or are rejected by the gates.
- **H8.** A second recipe generation, selected by 9.4 on some subsets, has a lower labels-to-target than the first on subsets neither saw.
- **H9.** Unrouted training (every disagreement trains L3) raises eval false-support risk compared with routed training (6.5) at equal label counts.

Reads are logged like other dev reads. The learn-sim never touches test or lock splits, and dataset rows are never committed: the harness reads them from the local cache as the AggreFact tools do.

## 11. Phases and implementation tracks

Each track is sized for one Sonnet implementation session, unless marked. Tracks run one at a time, in order; dependencies are noted. "Done" means merged with tests green and the stated evidence recorded.

| Track | Content | Depends on | Done when |
| --- | --- | --- | --- |
| **S1 Capture (R6b)** | Migration with `claims`, `labellers`, `judgements`, `signals`, `artefacts`, `holdouts`; claim rows written on every answer and verify; `audit_p` and `active_p` draws; feedback rows also enqueue; store APIs and unit tests; trace export includes the new rows | — | a migration test on a copy of an old DB passes; every new trace produces claim rows; consent defaults to `local` (tested); no network calls (tested) |
| **S2 Review UI and API** | `POST /v1/claims/{id}/judgements` (inline), blind review queue endpoints, Ask and Trace "confirm or dispute" with reasons, "show me where" span picker, blind review screen (no verdict or score shown; `shown` recorded), control planting from `lumen-certify` mutators, daily budget setting | S1 | end-to-end test: dispute → queued → blind label stored with `review_mode=blind`; controls hidden in the UI and graded; web tests green |
| **S3 Label model** | `lumen-stats::labels`: Beta-anchored two-coin Dawid-Skene, pessimistic weights, acceptance rule with the asymmetric two-person rule, κ and α, `miss_bound` wiring, confident-learning re-review hook; HT and active-inference estimators over `audit_p` and `active_p` | S1 | property tests: recovers simulated reliabilities within tolerance; acceptance worked example (5.2) as a unit test; single-labeller path uses controls only |
| **S4 learn-sim** (Python, `lumen_lab`) | Section 10 harness, labeller and adversary simulators, drift scenario, all arms behind a common interface calling the Rust estimators through the CLI or the existing bindings; prereg doc | S3 | prereg merged before the first run; the no-learning arm reproduces the shipped dev BAcc within 0.1; harness runs on a free GitHub runner within its time limit |
| **S5 L1 calibration and thresholds** | Hierarchical Platt, Venn-Abers, LTT per collection, ACI on the cut, EM label-shift display correction, e-process alarm wiring, artefact registry and pointer swap, gate runner G2 to G4 and G6 (calibration artefacts), Thresholdout holdouts | S3, S4 | H1, H4 and H6 evaluated in learn-sim and recorded; rollback test; Observatory shows per-collection cut, interval and alarms |
| **S5b Memory, routing, probes, consolidation** | L0 exact memory with revision invalidation and asymmetry; near-memory kNN features; the review "was the evidence shown?" question and routing table; probe generation and local regression gate; the nightly consolidation scheduler (6.7) with the executive's compute allocation and the Observatory report | S5 | H7 and H9 evaluated in learn-sim; memory invalidation on a new revision tested; probes never enter training or risk estimates (tests); consolidation runs one heavy job at a time and stops under memory pressure |
| **S6 L2 re-ranker** | Feature logging, pairwise logistic re-ranker with $w=0$ default, opt-in exploration with propensities, replay gate, end-to-end G3 | S5 | learn-sim L2 arm reported; recall gate tested; with exploration off, implicit signals provably unused (test) |
| **S7 L3 adapters** (Python extra; may need two sessions) | `lumen-lab learn`: head-only, BitFit, LoRA; rehearsal pack and Fisher file format; ONNX export, QInt8, P-B9 parity; G1 gate pack; G5 shadow mode in the server | S5; ADR 0022 for the rehearsal pack | PM-4 and PM-6 measured; H2, H3 and H5 evaluated; peak RAM ≤ 2.0 GB recorded; shadow flips feed the active stream |
| **S8 A21 local side** | Consent UI per claim, licence text, redaction and preview, signed package format, withdrawal requests, README statement, ADR draft | S2 | packaging rejects unconsented, Decido-1 and eval-set-matching claims (tests); the README states the default |
| **S9 Commons service** (separate closed repository) | Ingest, dedup, PII re-scan, quarantine, contributor reputation, maintainer re-review queue, DPA/SISA training, certificate report, DP telemetry endpoint | S8 | end-to-end on synthetic contributions; certificate and deletion tests; the ADR accepted before any model trained on Commons data ships |
| **S10 Recipe evolution** (Python, `lumen_lab`, release-level) | Recipe format as an artefact, population search with per-domain elites, leave-one-subset-out fitness, Thresholdout-guarded selection, recipe challenger at Clock 2 | S7; S9 telemetry optional | H8 evaluated; a selected recipe ships as an artefact through G1 to G6 |
| **F9 Federated adapters** (conditional research) | DP-FTRL simulation at the real population size, trimmed-mean aggregation | PM-9 | entered only if PM-9's bound holds |

**Order.** S1 → S2 → S3 → S4 → S5 → S5b → S6 → S7 → S8 → S10 → S9.

- S4 comes before any learner, so every learner is measured from its first commit.
- S6 and S8 are independent of each other after S5, and may run in either order.

## 12. Open-source strategy: where the moat is

### 12.1 The honest premise

Lumen is Apache-2.0.

- Anything in the repository can be read, copied and run.
- Hiding an algorithm in an open repository is not possible.
- Making the maths obscure only makes the product worse to audit, and auditability is what "certified grounding" sells.

So none of the methods in this document is a moat. Dawid-Skene, LTT, ACI and LoRA are all published (section 3). Publishing Lumen's composition of them *helps* adoption and trust.

Three things cannot be copied by forking:

1. data that only exists because many people used the product;
2. evaluations nobody else can see;
3. the name and the service.

The design puts the moat there.

### 12.2 What is open, and what is not

| Layer | Status | Why |
| --- | --- | --- |
| Engine code: capture, review, label model, L1 to L3 learners, gates, learn-sim | **Open** (Apache-2.0) | It generates the data. Every local deployment that runs it can opt into the Commons, and auditors need to read the gates |
| Base shipped models and their gate pack | **Open weights**, licences as today (ADR 0019 and 0022) | Adoption first; the local-first promise needs a free, strong default |
| Local adapters and labels | **The deployment's own** | Never leave without consent |
| Commons dataset (consented, blind-reviewed, real RAG claims) | **Not open at first.** Owner decision 13.1 on time-lagged release | This is the asset forks cannot rebuild |
| Commons-trained weights (a stronger tier) | **Licensed** (12.3) | The return on the dataset |
| Private held-out evaluation sets (natural, adversarial, per domain) | **Never published** | A public test set gets trained on; a private one keeps "Lumen-certified" meaningful, and its value grows with use |
| Hosted learning service: Commons, multi-labeller review, cross-team learning, SSO, audit export | **Closed, paid for teams of more than 10** | The paid tier the plan allows; the service is the hard part to run |
| Trademark "Lumen" and the certification mark | **Reserved** by a trademark policy | Forks may use the code, not the name or the "certified" claim |

### 12.3 Licences for weights and data

**Weights.** There are three options:

- **(a) Apache-2.0 or MIT.** Maximum adoption, no capture.
- **(b) An OpenRAIL-style licence.** Use restrictions, still free.
- **(c) A community licence with a size threshold.** Free for organisations or deployments of up to 10 users, commercial licence above. This mirrors the plan's team threshold. Precedents exist for revenue or size-gated model licences (Llama 2's monthly-active-user clause, Stability AI's community licence). This is cited as precedent only; terms need legal review.
- **Caveat.** Whether weights are copyrightable is unsettled in several jurisdictions. Enforcement should rest on contract (download terms, the hosted service's terms) as much as on copyright.
- **Recommendation.** Keep (a) for the base tiers, and use (c) for Commons-trained tiers.

**Data in.** Contributors grant Lumen a licence through a short contributor data agreement:

- perpetual, worldwide, the right to train and distribute models, and the right to redistribute the claim records;
- they keep their own rights;
- consent is per claim, and withdrawal is honoured for future versions (SISA, 9.1).

**Data out.** Options:

- CDLA-Permissive-2.0 (built for data, permits model training with few conditions);
- ODC-BY or CC BY 4.0 (attribution);
- CDLA-Sharing (share-alike for data);
- CC BY-ND, which is what AggreFact uses. It is a poor fit for a training dataset, because it blocks derivatives.

Recommendation, owner decision 13.1: **time-lagged release.** Each Commons snapshot becomes public under CDLA-Permissive-2.0 18 months after it is frozen.

- The community gets a growing open dataset, which builds trust and lets researchers audit Lumen's claims.
- The trained models always run 18 months of real data ahead.
- The private held-out sets are never released.

### 12.4 Why the advantage compounds, and when it would not

**The loop.**

1. Adoption (free local engine) produces disputed and confirmed claims.
2. A share are consented and blind-reviewed into the Commons.
3. Commons-trained tiers are more accurate on *real* RAG traffic, the distribution no public benchmark samples.
4. Better accuracy and the certification mark drive adoption and paid teams.
5. The active stream concentrates new labels on the current model's frontier, so each label is worth more than a random one (H3 measures this).

**What a fork with the code lacks.**

- the Commons and its history: drift over time is itself data;
- the private held-out sets, so it cannot credibly certify;
- the contributor reputation graph that screens poison;
- the mark.

To catch up, it must recruit a comparable user base, *and* run blind review with controls for the same length of time.

**When it would not compound.** Data moats fail when learning curves flatten [ref 44]. Three tests show whether Lumen's does:

- **Marginal value of data.** After each Commons version, plot dev BAcc against the logarithm of dataset size, per domain. If the slope on new domains stays positive while it flattens on old ones, the moat is in the long tail. If it flattens everywhere, the moat is the evaluation sets and the service, not the data, and the strategy should lean on those. This is **PM-10**, reported per release.
- **Distribution gap.** Measure how far Commons claims lie from AggreFact's in the checker's embedding space (**PM-11**). The bigger the gap, the less public data can substitute.
- **The network learns to learn.** Recipes ship as open defaults, so a fork gets the current one. What a fork does not get is the process that selects the next one: the lineage of evaluated recipes (failures included), the per-domain elites, the real-traffic telemetry, and the private sets that score them. If H8 holds release after release, Lumen learns each new customer's collection from fewer labels than the last release did. A competitor starting from the same code starts from the same recipe and stays there.
- **Re-creation cost.** The labour hours behind the Commons (sum of `seconds` in judgements) are a lower bound on what a competitor must spend. Report it.

**What not to do.**

- Do not relicense the core code to a source-available licence. Relicensing has repeatedly produced community forks: OpenTofu after Terraform's change to the Business Source License, OpenSearch after Elasticsearch's change. It would cost the adoption that feeds the loop.
- Keep the closed parts in separate repositories (S9), so the open repository stays fully Apache-2.0.

## 13. Owner decisions

Decided by the owner on 2026-12-15:

1. **Commons data-out licence and lag:** CDLA-Permissive-2.0, 18 months after each snapshot is frozen.
2. **Licence for Commons-trained weights:** a community licence, free up to the 10-user threshold, with a commercial licence above it. The base tiers stay as today.
3. **Default review budget and audit rate:** 10 claims a day and a 2% audit rate.
4. **Local adapter training:** off by default, opt-in with one click once its conditions hold.
5. **Trademark policy** for "Lumen" and the certification mark: drafted alongside S8.
6. **Rehearsal on the base model's own licensed training data** during L3 training (6.3): yes, the rehearsal pack ships. It adds no new label source; A20's "own human labels only" governs the labels that move the model, and rehearsal only holds it near the base.
7. **Construction-labelled probes as training negatives** (6.6): no. Probes are used for gates only and are never training data.

## Planned measurements

| Id | What | Where |
| --- | --- | --- |
| PM-1 | Share of inline judgements that copy the shown verdict (anchoring) in real use vs blind | S2 telemetry, local, plus learn-sim prior |
| PM-2 | Sensitivity of acceptance and gates to the reliability prior strength $\kappa$ | S4 |
| PM-3 | Control vs natural-item accuracy gap for B3 reviewers | S4, from B3 review files |
| PM-4 | Peak RAM and wall time of head-only, BitFit and LoRA training on a 4-core, 5.8 GB machine | S7 |
| PM-5 | ACI step $\eta$ that minimises time-in-violation without excess tightening | S4 and S5 |
| PM-6 | Label counts at which each L3 option first passes G4 | S4 and S7 |
| PM-7 | Thresholdout noise and query budget that keep gate false-promotion at or below $\delta$ | S4 and S5 |
| PM-8 | DPA certificate distribution at realistic contributor counts | S9 |
| PM-9 | DP-FTRL accuracy cost at the actual opted-in population, $\rho \le 2$ | F9 gate |
| PM-10 | Marginal value of Commons data per domain (BAcc vs log size) | each Commons release |
| PM-11 | Embedding-space distance between Commons and AggreFact claims | each Commons release |
| PM-12 | Share of claims in real traffic that repeat on the same evidence revision (L0 exact-hit rate) | local Observatory; opt-in DP telemetry |
| PM-13 | Labels-to-target $L^*$ per recipe generation on held-out collections | S10, each release |
| PM-14 | Blind-review agreement with construction labels, per mutation type | S5b, from B3 review files |

## References

1. D. D. Lewis, W. A. Gale. A sequential algorithm for training text classifiers. SIGIR 1994. arXiv:cmp-lg/9407020.
2. J. T. Ash et al. Deep batch active learning by diverse, uncertain gradient lower bounds (BADGE). ICLR 2020. arXiv:1906.03671.
3. B. Settles. Active learning literature survey. University of Wisconsin-Madison TR 1648, 2009.
4. J. Kossen et al. Active testing: sample-efficient model evaluation. ICML 2021. arXiv:2103.05331.
5. S. Karamcheti et al. Mind your outliers! Investigating the negative impact of outliers on active learning for visual question answering. ACL 2021. arXiv:2107.02331.
6. T. Zrnic, E. J. Candès. Active statistical inference. ICML 2024, PMLR 235. arXiv:2403.03208.
7. J. Platt. Probabilistic outputs for support vector machines and comparisons to regularized likelihood methods. Advances in Large Margin Classifiers, 1999.
8. B. Zadrozny, C. Elkan. Transforming classifier scores into accurate multiclass probability estimates. KDD 2002.
9. C. Guo et al. On calibration of modern neural networks. ICML 2017. arXiv:1706.04599.
10. V. Vovk, I. Petej. Venn-Abers predictors. UAI 2014. arXiv:1211.0025.
11. A. N. Angelopoulos, S. Bates. A gentle introduction to conformal prediction and distribution-free uncertainty quantification. arXiv:2107.07511.
12. A. N. Angelopoulos et al. Conformal risk control. ICLR 2024. arXiv:2208.02814.
13. A. N. Angelopoulos et al. Learn then test: calibrating predictive algorithms to achieve risk control. arXiv:2110.01052.
14. I. Gibbs, E. J. Candès. Adaptive conformal inference under distribution shift. NeurIPS 2021. arXiv:2106.00170.
15. A. N. Angelopoulos, E. J. Candès, R. J. Tibshirani. Conformal PID control for time series prediction. NeurIPS 2023. arXiv:2307.16895.
16. M. Saerens, P. Latinne, C. Decaestecker. Adjusting the outputs of a classifier to new a priori probabilities: a simple procedure. Neural Computation 14(1), 2002.
17. Z. C. Lipton, Y.-X. Wang, A. Smola. Detecting and correcting for label shift with black box predictors. ICML 2018. arXiv:1802.03916.
18. T. Joachims, A. Swaminathan, T. Schnabel. Unbiased learning-to-rank with biased feedback. WSDM 2017. arXiv:1608.04468.
19. E. Agichtein, E. Brill, S. Dumais. Improving web search ranking by incorporating user behavior information. SIGIR 2006.
20. A. Ziegler et al. Productivity assessment of neural code completion. MAPS 2022. arXiv:2205.06537.
21. L. Li et al. A contextual-bandit approach to personalized news article recommendation. WWW 2010. arXiv:1003.0146.
22. O. Chapelle, T. Joachims, F. Radlinski, Y. Yue. Large-scale validation and analysis of interleaved search evaluation. ACM TOIS 30(1), 2012.
23. L. Ouyang et al. Training language models to follow instructions with human feedback. NeurIPS 2022. arXiv:2203.02155.
24. R. Rafailov et al. Direct preference optimization. NeurIPS 2023. arXiv:2305.18290.
25. K. Ethayarajh et al. KTO: model alignment as prospect theoretic optimization. ICML 2024. arXiv:2402.01306.
26. A. P. Dawid, A. M. Skene. Maximum likelihood estimation of observer error-rates using the EM algorithm. Applied Statistics 28(1), 1979.
27. J. Whitehill et al. Whose vote should count more: optimal integration of labels from labelers of unknown expertise (GLAD). NeurIPS 2009.
28. V. C. Raykar et al. Learning from crowds. JMLR 11, 2010.
29. D. Hovy et al. Learning whom to trust with MACE. NAACL 2013.
30. R. J. Passonneau, B. Carpenter. The benefits of a model of annotation. TACL 2, 2014.
31. A. Ratner et al. Snorkel: rapid training data creation with weak supervision. VLDB 2018. arXiv:1711.10160.
32. D. Y. Fu et al. Fast and three-rious: speeding up weak supervision with triplet methods. ICML 2020. arXiv:2002.11955.
33. C. G. Northcutt, L. Jiang, I. L. Chuang. Confident learning: estimating uncertainty in dataset labels. JAIR 70, 2021. arXiv:1911.00068.
34. D. Oleson et al. Programmatic gold: targeted and scalable quality assurance in crowdsourcing. HCOMP 2011.
35. J. Kirkpatrick et al. Overcoming catastrophic forgetting in neural networks. PNAS 2017. arXiv:1612.00796.
36. D. Rolnick et al. Experience replay for continual learning. NeurIPS 2019. arXiv:1811.11682.
37. X. Li, Y. Grandvalet, F. Davoine. Explicit inductive bias for transfer learning with convolutional networks (L2-SP). ICML 2018. arXiv:1802.01483.
38. N. Houlsby et al. Parameter-efficient transfer learning for NLP. ICML 2019. arXiv:1902.00751.
39. E. Ben Zaken, S. Ravfogel, Y. Goldberg. BitFit: simple parameter-efficient fine-tuning for transformer-based masked language-models. ACL 2022. arXiv:2106.10199.
40. E. J. Hu et al. LoRA: low-rank adaptation of large language models. ICLR 2022. arXiv:2106.09685.
41. D. Biderman et al. LoRA learns less and forgets less. TMLR 2024. arXiv:2405.09673.
42. A. Karpathy. Keynote, CVPR 2021 Workshop on Autonomous Driving, and Tesla AI Day 2021; summarised in IEEE Spectrum, "Tesla's Autopilot depends on a deluge of data", 2022.
43. B. Nelson et al. Exploiting machine learning to subvert your spam filter. USENIX LEET 2008.
44. M. Casado, P. Lauten. The empty promise of data moats. Andreessen Horowitz, 2019.
45. H. B. McMahan et al. Communication-efficient learning of deep networks from decentralized data. AISTATS 2017. arXiv:1602.05629.
46. M. Abadi et al. Deep learning with differential privacy. CCS 2016. arXiv:1607.00133.
47. H. B. McMahan et al. Learning differentially private recurrent language models. ICLR 2018. arXiv:1710.06963.
48. K. Bonawitz et al. Practical secure aggregation for privacy-preserving machine learning. CCS 2017.
49. Ú. Erlingsson, V. Pihur, A. Korolova. RAPPOR: randomized aggregatable privacy-preserving ordinal response. CCS 2014. arXiv:1407.6981.
50. Z. Xu et al. Federated learning of Gboard language models with differential privacy. ACL 2023 Industry Track. arXiv:2305.18465.
51. N. Carlini et al. Poisoning web-scale training datasets is practical. IEEE S&P 2024. arXiv:2302.10149.
52. E. Bagdasaryan et al. How to backdoor federated learning. AISTATS 2020. arXiv:1807.00459.
53. P. Blanchard et al. Machine learning with adversaries: Byzantine tolerant gradient descent (Krum). NeurIPS 2017.
54. D. Yin et al. Byzantine-robust distributed learning: towards optimal statistical rates. ICML 2018. arXiv:1803.01498.
55. J. Steinhardt, P. W. Koh, P. Liang. Certified defenses for data poisoning attacks. NeurIPS 2017. arXiv:1706.03691.
56. A. Levine, S. Feizi. Deep partition aggregation: provable defense against general poisoning attacks. ICLR 2021. arXiv:2006.14768.
57. L. Bourtoule et al. Machine unlearning (SISA). IEEE S&P 2021. arXiv:1912.03817.
58. C. Dwork et al. The reusable holdout: preserving validity in adaptive data analysis. Science 349, 2015; preprint arXiv:1506.02629.
59. P. S. Thomas et al. Preventing undesirable behavior of intelligent machines. Science 366, 2019.
60. J. L. McClelland, B. L. McNaughton, R. C. O'Reilly. Why there are complementary learning systems in the hippocampus and neocortex. Psychological Review 102(3), 1995.
61. D. Kumaran, D. Hassabis, J. L. McClelland. What learning systems do intelligent agents need? Complementary learning systems theory updated. Trends in Cognitive Sciences 20(7), 2016.
62. U. Khandelwal et al. Generalization through memorization: nearest neighbor language models. ICLR 2020. arXiv:1911.00172.
63. N. Papernot, P. McDaniel. Deep k-nearest neighbors: towards confident, interpretable and robust deep learning. arXiv:1803.04765.
64. G. M. van de Ven, H. T. Siegelmann, A. S. Tolias. Brain-inspired replay for continual learning with artificial neural networks. Nature Communications 11, 2020.
65. C. Finn, P. Abbeel, S. Levine. Model-agnostic meta-learning for fast adaptation of deep networks. ICML 2017. arXiv:1703.03400.
66. M. Jaderberg et al. Population based training of neural networks. arXiv:1711.09846.
