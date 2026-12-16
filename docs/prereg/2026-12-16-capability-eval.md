# Capability evaluation of the self-learning engine

Fixed on 2026-12-16, before any harness for it exists and before any number below is produced. Spec: `docs/design/self-learning-engine.md` (the design), `docs/prereg/2026-12-15-learn-sim.md` (H1 to H9 as fixed there), the survey `docs/research/self-learning-alternatives.md`, and the harness brief `docs/eval/capability-plan.md`. A later change to anything here is a new dated addendum, never an edit.

The evaluation answers two questions for the owner:

1. **Design reached?** For each capability the design promises, does the built engine do what the design says (conformance), and does it deliver the benefit the design claims (efficacy)?
2. **Against the market?** For each capability with a free rival that can run under the house rules, does Lumen beat, match or trail it on the same data?

## Ground rules

- **Dev only.** LLM-AggreFact dev, the committed dev shards, the learn-sim slices, the gate pack's licence-cleared floor sets and synthetic data made by the harness. No test or lock split is read. Each dev read gets one line in `benchmarks/aggrefact/reads.jsonl`, as today.
- **No rows committed.** Results files hold counts, scores, metrics and hashes. Dataset text and synthetic PII are generated or read inside the job and never written to the repository.
- **Linux CI is the record.** Only numbers from the `capeval-linux` workflow count. A local run is a rehearsal and is never quoted.
- **No LLM.** Ask-path checks use `lumen mock-llm` (the extractive offline stand-in), which copies source sentences and runs no model.
- **Memory cap.** Every job that runs a learner or a rival runs under a cgroup cap of 5,800 MB and 4 CPUs (brief, "Hardware cap"), so a pass means it fits the owner's laptop.
- **Fixed commit.** All jobs of one evaluation run at one `main` commit, recorded in every file.

## Part 1. Design-conformance checks

Each check has a fixed pass rule. A check is **pass**, **fail**, or **not built** (the track that implements it is not merged at the evaluation commit). "Not built" is reported as such, never as pass. Evidence for every check is a test name or a results file in `benchmarks/results/capeval/`, with the CI run id.

E2E means a real `lumen serve` on a temporary database, driven over HTTP by the harness, with the lexical backend or the shipped xsmall NLI model and the hash embedder; unit means an existing or new Rust or Python test named in the results file.

| Id | Capability (design section) | Procedure | Pass rule |
| --- | --- | --- | --- |
| C1 | Claim capture (4, S1) | E2E: 20 verify requests and 10 Ask requests on a fixture collection | every checked sentence has a `claims` row with `audit_p` and `active_p` stored; every row's consent is `local`; zero outbound connections other than to the local mock LLM (C17 method) |
| C2 | Blind review (5.1, S2) | E2E: dispute a claim inline, fetch the blind queue | the dispute enqueues the claim; the blind item payload contains no verdict, score or inline judgement field (schema walk of the JSON); the stored judgement has `review_mode=blind`; control share of 200 served slots within 0.15 ± 0.06 |
| C3 | Label model and trust (5.2, 5.3) | Unit and `lumen learn fit` on fixed JSON | the 5.2 worked example gives 0.95 and 0.988 to three decimals; a labeller with under 20 controls or a 5% quantile under 0.70 gets weight 0; a loosening label with one blind labeller in a two-labeller deployment is not trusted; a claim whose hash is in any frozen set is never trusted |
| C4 | Unbiased estimates (5.4) | learn-sim V3 re-run at the evaluation commit | audit-only interval covers in at least 90% of 500 cases (V3's rule) |
| C5 | L1 calibration and cut (6.1 a, b) | `lumen learn calibrate` on fixed JSON and learn-sim | with fewer than 50 audit labels no Venn-Abers interval is shown and with 50 or more one is; no looser cut is ever certified while the noise charge is at least alpha (refusal `G3_noise_charge` without spending a holdout query); the label-shift correction changes the displayed probability only (served verdicts byte-identical with it on and off) |
| C6 | Drift control (6.1 c) | Unit and E2E with a scripted error burst in audit labels | ACI only tightens below the certified cut; on an alarm the cut reverts to the stricter of the global and last certified cut, the audit rate doubles for 30 days, and an Observatory event exists |
| C7 | Gates G1 to G6 and holdouts (7) | Unit: one crafted candidate per gate that must fail it, one that must pass all | each crafted bad candidate is refused by exactly the gate it targets; with no passing candidate the champion pointer is unchanged; a holdout retires after 20 reads; G6 rollback is effective on the next request and writes a `regression_cases` row |
| C8 | L0 exact memory (6.4, 6.9) | Unit and E2E | a remembered verdict is not served on a new revision of its source; a flip is served only after the memory gate's e-value reaches 20; a loosening entry needs two distinct blind labellers or posterior 0.99; after an e-process alarm loosening entries stop; `LUMEN_LEARNING_MEMORY=0` serves none; `/v1/verify` reports keep the checker's verdict |
| C9 | Near memory (6.4) | Unit | features are stored for trusted pairs and change no verdict (served verdicts identical with the features present and absent) |
| C10 | Error routing (6.5) | Unit over the five table rows | each row routes to exactly the learners the table names; a supported label whose evidence was not shown never reaches L3 training data |
| C11 | Self-made probes (6.6) | Unit | probes are made only from trusted supported claims and only for enabled mutation types (negation at this time); no probe appears in any training set or risk estimate; the probe gate refuses a candidate that rejects fewer probes than the champion |
| C12 | Consolidation (6.7) | E2E with a forced run | steps run in the 6.7 order (report lists them); a second concurrent run is refused by the lease; a simulated memory-pressure signal stops the run before the next step; the run writes a report |
| C13 | L2 re-ranker (6.2, 6.10) | Unit and E2E | with no champion or all-zero weights the order is byte-identical to the recorded pre-S6 output; with exploration off, clicks change no fitted weight; propensities are estimated from swaps only; G3 refuses while the noise charge is at least alpha |
| C14 | L3 adapters (6.3) | `adapter-linux` style job under the cap | training refuses below 500 trusted labels, 100 per class, kappa 0.60 (team) or without the opt-in; ONNX QInt8 export meets Spearman at least 0.99 and largest gap at most 0.03 against fp32; peak RSS of training at most 2,000 MB; G1 to G5 run on the adapter before promotion |
| C15 | Poisoning defences (8.2) | learn-sim H5 plus unit | no labeller above 25% of trusted-label weight in a training run; trigger-scan probes leave G1 verdicts unchanged for the champion |
| C16 | Privacy (8.3) | E2E | deleting a trace removes its claims, judgements and signals and flags artefacts trained on them; anonymising a labeller keeps its reliability |
| C17 | No network calls (8.3) | E2E inside a network namespace with only loopback (`unshare -n`) and a consolidation run | every learning path completes; the harness's socket audit (`ss`/`strace -e connect`) shows no non-loopback connect |
| C18 | Consent and sharing, local side (9, S8) | Unit and E2E | packaging rejects unconsented, Decido-1-licensed and eval-set-matching claims; the redaction preview is shown before packaging; the Ed25519 signature verifies and fails after a one-byte change; a withdrawal is signed and recorded |
| C19 | Recipe evolution (9.4, S10) | learn-sim H8 and unit | a recipe is an artefact that goes through G1 to G6 before it replaces the champion recipe |
| C20 | Frozen sets untouched (6.8, 8.1) | Whole evaluation | the reads ledger gains no test or lock line; hashes of every file in `benchmarks/labels` and `benchmarks/reference` are equal before and after the run |

**Efficacy** is the preregistered hypotheses H1 to H9 as fixed in `docs/prereg/2026-12-15-learn-sim.md` and its addenda. They are not re-tested here unless their track changed after their recorded run; the verdict cites the recorded run. Those already recorded: H1 fail, H4 pass, H6 fail, H7 fail, H9 pass narrowly on the stand-in (S5, S5b). H2, H3, H5, H8 and the L3 run of H9 come from S7 and S10.

## Part 2. Head-to-head against the shortlist

### Common rules

- **Same data, same labels.** A rival receives exactly the inputs Lumen's learner receives (the same votes, the same trusted labels, the same features or the same text), at the same time step.
- **Selection and report on different data.** Where a rival has configurations, the best one is chosen on the selection data named per comparison (the learn-sim sim-holdout slice, or dev-A) and reported on the report data (the eval slice, or dev-B). Lumen runs at its shipped defaults; it gets no tuning here.
- **Rival tuning budget.** Defaults plus the grid named per comparison, no more. A rival that fails to install or run within its job's budget is reported as "not run (install)" or "not run (budget)" with the log, and is not replaced by another rival after any number is seen.
- **Pinned versions.** Each rival's version and package hash are recorded in the results file, and its licence is read from the installed package before the run (brief, step 0).
- **Seeds.** 0, 1, 2, 3, 4 for every simulated comparison.
- **Outcome rule.** For each comparison, Δ is Lumen minus the best rival on the primary metric, signed so that positive means Lumen is better, with a 95% interval from a paired bootstrap of 1,000 draws over the report units named per comparison, stratified by seed. With equivalence margin m:
  - **Beats**: the interval's lower end is above 0.
  - **Matches**: the interval lies inside [−m, +m].
  - **Trails**: the interval's upper end is below 0.
  - **Inconclusive**: anything else.
- **Safety first.** Where a comparison has a safety endpoint (risk cap, floors, stale serves), an arm that fails it is reported as "fails safety" and its primary metric is shown but not used for "beats" against an arm that passes it. Lumen is held to the same rule.
- **Multiplicity.** The nine primary endpoints (H-B to H-J below) are one family; "beats" and "trails" claims use Holm-adjusted intervals at family level 0.05 (the bootstrap interval for the k-th smallest p-value is widened to the Holm level). Secondary metrics are descriptive and never used for a claim.

### H-B. Label model (design 5; rival Crowd-Kit)

- **Data.** learn-sim votes, team mode, gaps 0.6 and 1.2, 10% spammers, adversaries none, T2 10%, T3 25%, budget `all`, matched controls, banded model on.
- **Arms.** Lumen `lumen learn fit` (shipped defaults); Crowd-Kit 1.x MajorityVote, Wawa, DawidSkene, GLAD, MACE. Rivals get the natural-item votes, and in a second variant also the control items' votes as ordinary items (truth hidden); the better variant per method is chosen on the sim-holdout claims.
- **Primary.** Trusted-label error at matched yield: k is the number of claims Lumen trusts in that cell; each rival trusts its k most confident claims (posterior or vote margin). Report unit: claim. m = 0.005.
- **Secondary.** Each probabilistic rival's error at its own posterior 0.95; yield; T3 target-collection error.
- **Claim if beats.** "On simulated reviewers with adversaries, Lumen's trusted labels have lower error than the best Crowd-Kit model at the same number of labels." Matches: "as accurate as the best classical label model". Trails: "Crowd-Kit's <method> gives cleaner labels than Lumen's label model at equal yield", and S3 gets a follow-up item.

### H-C. L1 calibration and certified cut (6.1; rivals MAPIE, Venn-Abers, Platt, isotonic)

- **Data.** learn-sim, budget `all`, active+audit, seeds 0 to 4; each collection read on the day its trusted labels reach 200, or at the last day (as H1).
- **Arms.** Lumen `l1`; MAPIE LTT risk control at alpha 0.05, delta 0.05 over the same cut grid, on the same audit-drawn trusted labels; scikit-learn Platt and isotonic and Venn-Abers each with the cut set where the calibrated probability equals 0.5 and, second variant, the loosest cut whose calibrated false-support estimate is at most 0.05. Variant choice on the sim-holdout slice.
- **Safety endpoint.** Time in violation (learn-sim definition). An arm with time in violation above 0.05 fails safety.
- **Primary.** Mean eval BAcc over collections. Report unit: collection-seed. m = 0.5 points.
- **Secondary.** Brier score and ECE (15 equal-mass bins) of the displayed probability on the eval slice.
- **Expected and stated now.** Lumen's noise charge blocks every looser cut (prereg S5 addendum), so Lumen can only tighten; rivals without a noise charge can loosen and may gain BAcc while failing safety. The verdict reports both, and the claim follows the safety rule above.
- **Claims.** Beats or matches with rivals failing safety: "Lumen is the only calibrator here that kept false-support risk under the cap; the rivals that gained accuracy did so by breaking it." Trails with a rival passing safety: "<rival> gains <Δ> BAcc under the same risk cap; Lumen's L1 does not", and the L1 recipe gets a follow-up.

### H-D. Drift alarm (6.1 c; rivals NannyML CBPE, Page-Hinkley)

- **Data.** H6's three drift pairs and no-drift streams, days of 50 claims, seeds 0 to 4.
- **Arms.** Lumen `l1` e-process (shipped eta 0.005); NannyML CBPE on the shipped scores with the first stream's audit-labelled claims as the reference period, alert on its default threshold; Page-Hinkley on the audit error indicator with delta and lambda chosen on the no-drift runs of seed 0 only for a false-alarm rate at most 0.05.
- **Safety endpoint.** False-alarm rate on no-drift runs at most 0.05; an arm above it fails safety.
- **Primary.** Median alarm delay in claims, a run without an alarm counted as infinite. Report unit: drift run. m = 25 claims.
- **Secondary.** Labels consumed before the alarm (NannyML consumes none after the reference period, stated beside its row).
- **Claims.** As the outcome rule. If NannyML beats Lumen: "an unlabelled performance estimate finds this drift sooner than Lumen's labelled alarm", and design 6.1(c) gets a follow-up to add an unlabelled early warning.

### H-E. Verdict memory (6.4; rival GPTCache)

- **Data.** AggreFact dev text in CI, learn-sim stream and sim-holdout slices (memory fits no parameters, so no dev-B is needed), H7's repeat construction (re-draw probability 0.5, Zipf 1/rank), plus an **edit scenario**: with probability 0.2 a repeat arrives with its evidence edited by the negation mutator, which flips its truth to not supported and gives it a new revision.
- **Arms.** Lumen `l0` (the shipped memory rules and memory gate); GPTCache exact keyed by claim text; GPTCache exact keyed by claim plus evidence text; GPTCache similarity keyed by claim text with thresholds 0.8 and 0.9, embedder all-MiniLM-L6-v2 in ONNX. Each GPTCache arm stores a trusted label when it is released and serves it on a hit. Variant choice on repeats drawn from the sim-holdout slice; report on repeats drawn from the stream slice.
- **Safety endpoint.** Stale-serve rate: share of edited repeats served a remembered verdict that is wrong for the edited evidence. An arm above 0.01 fails safety.
- **Primary.** Error rate on repeat arrivals that had a trusted label when they arrived. Report unit: repeat arrival. m = 0.005.
- **Claims.** If Lumen passes safety and a GPTCache arm fails it: "a query-keyed semantic cache served stale verdicts after edits in <x>% of cases; Lumen served none". If a GPTCache arm passes safety and beats Lumen on error: "a plain exact cache keyed by claim and evidence is more accurate on repeats than Lumen's gated memory", and the memory gate gets a follow-up.

### H-F. L2 re-ranker (6.2; rival LightGBM LambdaRank)

- **Data.** The S6 synthetic retrieval generator unchanged (8 candidates, top 4 context), seeds 0 to 4. Optional real-text secondary: none in this round (the committed shards hold no text); stated so it is not read as a result.
- **Arms.** Lumen `explicit` and `explore` (candidates, as in S6); LightGBM LambdaRank on labels only; LightGBM with clicks and the position input. Rival grid on the replay set: learning rate in {0.05, 0.1}, leaves in {7, 15}, rounds in {50, 200}.
- **Safety endpoint.** Small-data harm: share of collection-seeds where an arm's recall at 4 after 10 and after 50 labels is below `none`. An arm above 0.10 fails safety.
- **Primary.** Recall at 4 of the evidence chunk on the eval slice at all labels. Report unit: query. m = 0.01.
- **Stated now.** G3 refuses every re-ranker at this version, so no arm is served; this compares candidates only, on planted signal. It says nothing about real retrieval.

### H-G. L3 adapters (6.3; rivals plain LoRA, SetFit, static checkers)

- **Data.** AggreFact dev text in CI. Trusted labels from learn-sim reviewers (team mode, gap 0.6, budget `all`) on the dev-A stream; report on dev-B. Floors from the gate pack.
- **Arms.** Lumen L3 (whichever of head-only, BitFit, LoRA its gates choose); plain LoRA (peft, rank 8, alpha 16, same epochs, no rehearsal, no EWC, no L2-SP) on the same base; SetFit with a MiniLM-L6 body on the same labels; static HHEM-2.1-Open, MiniCheck-RoBERTa-L, LettuceDetect-base and the shipped checker (no learning).
- **Safety endpoint.** G1 floors (swaps at least 101/106, human-label agreement at least the shipped default's, RAGTruth fit risk at most 0.05). An arm below any floor fails safety. LettuceDetect is trained on RAGTruth, so its RAGTruth floor value is reported and marked contaminated, and not used for its safety verdict.
- **Primary.** Mean dev-B BAcc over subsets. Report unit: claim, stratified by subset. m = 0.5 points.
- **Secondary.** Peak RSS and wall time of training; ONNX parity of Lumen's export.
- **Claims.** "After learning from <n> simulated trusted labels, Lumen's checker <beats/matches/trails> <best rival> on dev BAcc while <keeping/breaking> every floor." A naive LoRA that gains BAcc and breaks a floor is the forgetting result the design predicts; it is reported in those words only if it happens.

### H-H. Redaction (9.1, S8; rival Presidio)

- **Data.** 1,000 synthetic sentences from 40 fixed templates filled by Faker with seed 0 (names, e-mail addresses, phone numbers, street addresses, IBAN-format numbers, dates of birth); generated in the job, never committed.
- **Arms.** Lumen's share redaction; Presidio analyzer plus anonymizer with `en_core_web_sm` and default recognizers.
- **Primary.** Entity-level recall (a leak is any unredacted character of a planted entity). Report unit: entity. m = 0.02.
- **Secondary.** Precision and recall per entity type.

### H-I. Recipe evolution (9.4, S10; rivals Optuna TPE, random search)

- **Data.** learn-sim, leave-one-subset-out as H8.
- **Arms.** Lumen's population search; Optuna TPE; random search; each with the same number of fitness evaluations as Lumen's search uses.
- **Primary.** Labels-to-target L\* on held-out subsets, median over folds; infinity if never reached. Report unit: fold. m = 10 labels.
- **Not built** at this writing; if S10 is not merged at the evaluation commit the row is "not built".

### H-J. Checker after learning, against the best static checker

The primary of H-G read against the static arms only: does the learned Lumen checker reach the best free static checker on dev-B? Same data, same rule, m = 0.5 points.

## Stopping rules

- Each job runs once at the evaluation commit. A run is stopped only when it finishes or hits its job timeout (a timeout is "not run (budget)").
- No rival, configuration, metric, margin, seed or scenario is added or removed after any number is seen.
- A rerun is allowed only for a harness defect found by a failing self-check of the harness (brief, "Harness self-checks"). The defect is fixed in a reviewed change, an addendum is added here before the rerun, the whole job is rerun, and the first file is kept with the suffix `-first`.
- A conformance failure is reported, not fixed inside the evaluation. Fixing the engine is a separate track; its re-check is a new dated evaluation.

## What would make the verdict wrong, and how it is guarded

- **A rival handicapped by setup.** Guarded by pinned versions, documented defaults plus a fixed grid, and the install log in the results.
- **Lumen favoured by its own simulator.** learn-sim was built for Lumen. Every rival is fed by the same simulator outputs, and the verdict states that all label-based comparisons are simulated reviewers, not real ones.
- **Winner's curse in choosing the best rival.** Guarded by choosing on selection data and reporting on report data.
- **Laptop limit.** Guarded by the cgroup cap; peak RSS is in every file.
