# Hardware tiers: capability that grows with the machine (design addendum, 2026-12-17)

Status: proposed; reviewed against the code on 2026-12-17, owner decisions D1 to D3 recorded in section 10. Linked from `docs/design/self-learning-engine.md` (section 6.3). Preregistration: `docs/prereg/2026-12-17-hardware-tiers.md`. Build brief: `docs/plans/2026-12-17-hardware-tiers-build.md`. This addendum changes no gate, no threshold and no shipped default. It ships no code.

## 1. The requirement

The owner's rule of 2026-12-17: the 5.8 GB, 4-CPU laptop is the floor, not the ceiling. Every feature must be highly capable on that laptop and must get measurably better on a stronger machine. Features combine, and the self-learning engine makes the whole app better with use. A client with more RAM, more cores or a GPU is never held to the laptop's capability, and the laptop keeps passing everything it passes today.

Two promises follow, and the rest of this document is how they are kept:

1. **Capability scales with the machine.** A larger tier turns knobs that a smaller one cannot afford: a larger model, a bigger cache, more parallel work, a bigger training budget.
2. **Safety does not.** What a learned or configured change must prove before it serves is identical on every tier. A bigger machine searches more widely. It never gets an easier test.

## 2. One tier layer for the whole app

Lumen already has the mechanism, so this track reuses it and adds nothing parallel.

- `lumen_models::Profile` has four values: `lite`, `standard`, `workstation`, `server` (`crates/lumen-models/src/profile.rs`).
- It is chosen by `Profile::select` from total RAM (cgroup-aware) and physical cores, and overridden, in order of precedence, by the global `--profile` flag, `LUMEN_PROFILE`, and `profile` in `lumen.toml` (`resolve`). `ProfileSource` records which one won.
- `Profile::settings(&Hardware)` returns `ProfileSettings` (CPU budget, async workers, embed batch and window, latency budget, vector bits). `lumen doctor` and `lumen settings` already print the result.
- `Hardware` already lists the ONNX execution providers the build can see (`execution_providers`).

**The tier is the existing `Profile`.** Every feature reads it through `lumen_models::System` and nothing else. No feature parses RAM or core counts itself.

### 2.1 Exact thresholds (already in the code, restated)

`Profile::select` picks the highest profile whose floor is met. RAM is in MiB (the code's `GIB` constant is 1024).

| Tier | Total RAM at least | Physical cores at least |
| --- | --- | --- |
| `lite` | none (the default, and the answer when RAM is unknown) | none |
| `standard` | 11,264 MiB (11 GiB) | 4 |
| `workstation` | 24,576 MiB (24 GiB) | 8 |
| `server` | 49,152 MiB (48 GiB) | 16 |

The 5.8 GB laptop is `lite` by detection, and `lite` is also what `LUMEN_PROFILE=lite` forces on any machine. Both RAM and cores must clear a floor, so a 64 GiB machine with 4 cores is `standard`.

### 2.2 The accelerator axis (the one addition)

A GPU is not a fifth tier. It changes how fast, and how large, GPU-bound work can run, and the existing `Profile` has no field for it. The addition is one small struct on `Hardware`:

```
Accelerator { kind: none | cuda, name, vram_mb }
```

- **Detected** for inference from the ONNX execution providers already listed (`CUDAExecutionProvider`), and for training from the Python side asking `torch.cuda` (section 5.1). VRAM comes from a device query (`nvidia-smi --query-gpu=name,memory.total`, short timeout), never from a guess; when the query fails the VRAM is unknown and nothing is promoted.
- **Release builds list no CUDA provider today.** `crates/lumen-models/src/onnx.rs` lists what the linked ONNX Runtime offers, and the pinned `ort` build (`=2.0.0-rc.15`, default features) is the CPU build. GPU inference therefore needs an opt-in build with a CUDA-enabled ONNX Runtime. Until such a build exists, the Rust detector reports `none` on every shipped binary, and the GPU arms of the evaluation use `torch` only (section 5).
- **Overridable** with `LUMEN_ACCEL=none|cuda` (and `--accel`, config key `accel`), same precedence as the profile. `none` forces the CPU path on any machine.
- **Fallback is always CPU.** If CUDA is requested or detected and a call fails (no device, out of memory, driver error), the work reruns on the CPU path of the same tier, and the event is logged with the reason. A failed GPU never fails the feature.

For GPU-bound work (training, large-model inference) the feature reads the **effective class**, not the profile alone:

```
effective_class = max(profile, class_from_vram)     when host RAM >= 8,192 MiB
effective_class = profile                            otherwise
class_from_vram: vram_mb >= 6,144 -> standard, >= 12,288 -> workstation, >= 24,576 -> server
```

The host-RAM condition keeps a small host from loading a model its RAM cannot stage. CPU-bound work always reads the profile. The VRAM cut-offs and the 8,192 MiB condition are design values; **PM-T1** (section 9) confirms or moves them from measured peak memory before any feature relies on them. Moving one is a dated addendum, never an edit.

### 2.3 What a tier means: an envelope, not a promise about the box

A tier names a **resource envelope** for background work: RAM, CPUs, parallel jobs, and the model sizes that fit. `capped.sh` (`benchmarks/capeval/capped.sh`) already enforces the laptop envelope with a cgroup (`MemoryMax=5800M`, `AllowedCPUs=0-3`). The build generalises it to `capped.sh --tier <name>` with one envelope per tier. Two consequences:

- A **laptop-tier result can be reproduced on any machine** by running the job under the `lite` envelope. This is how the preregistration compares tiers on one runner.
- A job never takes more than its tier's envelope, so a bigger tier cannot starve the server it shares the machine with. The existing rule (one background job at a time, yield to foreground work) holds inside the envelope.

## 3. Self-learning, first consumer: what each tier unlocks

### 3.1 The learning envelope per tier

| | `lite` | `standard` | `workstation` | `server` |
| --- | --- | --- | --- | --- |
| Job RAM cap | 5,800 MiB (today) | 9,000 MiB | 20,000 MiB | 40,000 MiB |
| Job CPUs | 4 (today) | 4 | 8 | 16 |
| Accelerator | CPU only unless the effective class is higher | CPU, or CUDA | CPU, or CUDA | CPU, or CUDA |
| Parallel jobs | 1 | 1 | 2 | 4 (CPU), or 1 per GPU |
| Checker base that may be trained and served | `nli-deberta-v3-xsmall` (today) | `nli-deberta-v3-small` | `nli-deberta-v3-base` | `nli-deberta-v3-large` |
| Adapter modes | head, BitFit, LoRA r8 (today) | and LoRA r16 | and LoRA r32 and full fine-tuning | the same as `workstation` |
| Training precision | fp32 (CPU) | fp32 (CPU) or fp16 autocast (CUDA) | fp16 autocast (CUDA) or fp32 | fp16 autocast (CUDA) or fp32 |
| Trusted labels per job | 2,000 (design 6.3) | 5,000 | 20,000 | 50,000 |
| Rehearsal pairs per job | today's default sample | up to 5,000 | up to 20,000 | up to 20,000 |
| Candidates per job, selected before the gates (`K`) | 1 | 1 | 3 | 5 |
| Trigger-scan tokens (section 4.3) | 3 (today) | 3 | 12 | 48 |

Rules for the table:

- **`lite` is defined as today's values.** The build pins each `lite` entry to the value the trainer and gate use now (`RANK`, `ALPHA`, `TRAIN_TOKENS`, `TRIGGER_TOKENS`, the 2,000-label rule), with a test (the build brief, `test_lite_unchanged`, and the prereg HT0). Where this table says "today", the code is the source and the table follows it.
- **Rehearsal stays inside ADR 0022.** The shipped pack holds at most 20,000 pairs (`MAX_PAIRS` in `lumen_lab/adapter/pack.py`). No tier asks for more. Raising the cap is an ADR 0022 amendment and the owner's decision, not a tier setting.
- **Each base needs its own Fisher file.** ADR 0022's `lumen-fisher/1` file is the squared-gradient diagonal of one base's weights, and the trainer refuses a file whose `weights_sha256` is not the base it loaded. The pack is shared (it is not tied to a base), but the Fisher file is not. For `small`, `base` and `large` the build computes one per base, once, with the same procedure and the same pack, on the pinned weights, and pins its SHA-256 in `benchmarks/tiers/pins.json`. A base without a pinned Fisher file may not be trained.
- **The label and rehearsal caps are deployment limits, not evaluation settings.** The learn-sim S7 run trains on every released trusted label (4,256 to 4,986 per seed, `benchmarks/results/learnsim/README.md`), more than the `lite` cap of 2,000. The preregistered comparison feeds every arm the same released labels and applies no label cap, so the arms differ in the learner only (prereg, "Same data").
- **The base ladder is a ceiling, not an order.** A deployment may configure any base at or below its tier (`learn.base`). The default for a tier is the largest base it may use. A deployment that opts into a smaller base keeps it.
- **Envelope numbers** leave at least 2 GiB under each floor (11,264 minus 9,000; 24,576 minus 20,000; 49,152 minus 40,000) for the OS and the running server. They are design values, confirmed or moved by **PM-T2**.
- **GPU is used when the effective class says so and it works**, and the same job on CPU produces a valid result, only slower (section 6).

### 3.2 Checker bases: sizes and licences

Sizes are the parameter counts on each model's card. "Total" is backbone plus embedding layer. fp32 memory is total parameters times 4 bytes, a lower bound for loading the weights, not for training (training adds gradients, optimiser state and activations; **PM-T2** measures it).

| Base | Layers x hidden | Backbone | Embedding | Total | fp32 weights | Licence of the backbone card (`microsoft/`) |
| --- | --- | --- | --- | --- | --- | --- |
| DeBERTa-v3-xsmall | 12 x 384 | 22M | 48M | about 70M | about 0.28 GB | MIT |
| DeBERTa-v3-small | 6 x 768 | 44M | 98M | about 142M | about 0.57 GB | MIT |
| DeBERTa-v3-base | 12 x 768 | 86M | 98M | about 184M | about 0.74 GB | MIT |
| DeBERTa-v3-large | 24 x 1,024 | 304M | 131M | about 435M | about 1.74 GB | MIT |

The checker versions that apply NLI are the `cross-encoder/nli-deberta-v3-*` models. Their cards state the licence and training data:

- `nli-deberta-v3-base`: Apache-2.0, trained on SNLI and MultiNLI, accuracy 92.38 on SNLI test and 90.04 on MNLI mismatched.
- `nli-deberta-v3-large`: Apache-2.0, trained on SNLI and MultiNLI, accuracy 92.20 and 90.49.
- `nli-deberta-v3-xsmall` and `-small` are the shipped pair (ADR 0019).

Layer counts and hidden sizes were read on 2026-12-17 from the `config.json` of each `cross-encoder/nli-deberta-v3-*` model: xsmall 12 x 384, small 6 x 768, base 12 x 768, large 24 x 1,024 (`num_hidden_layers`, `hidden_size`). The total parameter counts in the table equal the safetensors counts of those four models (70,831,619; 141,897,731; 184,424,963; 435,065,347). The backbone cards (`microsoft/deberta-v3-*`) declare MIT; the NLI fine-tunes that Lumen would load declare Apache-2.0 (above and ADR 0019). The build still records each `config.json` hash in `pins.json`.

**Licence position.** The base and large cards declare Apache-2.0 and the same training data (SNLI, MultiNLI) as the shipped pair. ADR 0019 originally cleared the xsmall and small models only. **Owner decision D2 (2026-12-17, yes)** extends ADR 0019 to `nli-deberta-v3-base` and `-large`; the dated amendment is in `docs/adr/0019-commercial-default-models.md`, and the wording for xsmall and small is unchanged. The extension is a licence clearance, not a change of default: no tier below the one that unlocks a base downloads it, `lite` keeps xsmall, and a release adds base or large to its default downloads only by its own decision.

Sources: [DeBERTa-v3-xsmall](https://huggingface.co/microsoft/deberta-v3-xsmall), [small](https://huggingface.co/microsoft/deberta-v3-small), [base](https://huggingface.co/microsoft/deberta-v3-base), [large](https://huggingface.co/microsoft/deberta-v3-large), [nli-deberta-v3-base](https://huggingface.co/cross-encoder/nli-deberta-v3-base), [nli-deberta-v3-large](https://huggingface.co/cross-encoder/nli-deberta-v3-large), read 2026-12-17; DeBERTa-v3: He, Gao, Chen, arXiv:2111.09543.

### 3.3 What the larger tier is expected to fix, and what is only measured

Four weak results on `lite` are known. Whether a larger tier changes them is a **measurement**, not an assumption, and the preregistration states what counts as a gain.

| Result today | What a larger tier changes | Why it might help | Why it might not |
| --- | --- | --- | --- |
| **H2:** the trained adapter (56.13 BAcc) is below the untrained base (58.75) and the shipped checker (69.11) | a base with more capacity, LoRA instead of head-only, `K` candidates picked by internal cross-validation | the trainer sees more labels, a stronger prior and a better chosen recipe | the labels may be too few or too noisy for any model; then no tier helps and the prereg records that |
| **H3:** active sampling never beats random | the learning curve is read with a stronger learner | a head-only learner on a frozen xsmall feature set may not be able to use the extra-informative labels | the sampler, not the learner, may be the limit |
| **H8:** the L1 ceiling; an L3 test needs about 17,800 trainings | the number of trainings is not what a tier buys; a tier buys a learner with headroom, which the H8 text names as the missing piece | L3 with headroom lets recipes differ | the 17,800-training test stays out of scope here (section 10, D3) |
| **C15:** the shipped checker flips about 10% of model-alone verdicts under rare tokens (61 flips over 3 tokens on 206 G1 claims, 618 pairs; reported from the CI run of the C15 branch, not yet in a committed result file, so P0 re-measures it) | a larger base, and more trigger tokens in the scan | larger NLI models may be less sensitive to appended nonsense | the sensitivity may come from the training data, not the size |

The H2 numbers were re-read on 2026-12-17 from `benchmarks/results/learnsim/README.md` (H2 table: `none` and `l1-recorded` 69.11, `l1-base` 58.75, `l3` 56.05, `l1+l3` 56.13) and are correct. The C15 figure has no committed result file yet (`benchmarks/results/capeval/README.md` is empty until the scored run); the preregistration therefore compares against its own HT4 measurement, not against this paragraph. The build step records the commit and the file of every reference number (P0).

## 4. How the gates stay identical across tiers

The rule: **a tier may change what is proposed, never what is accepted.** G1 to G6, Thresholdout and rollback (design section 7) take no tier input.

### 4.1 What is identical

- G1 floors (swaps at least 101/106, human-label agreement at least 94/100 and kappa at least 0.60, RAGTruth fit risk at most 0.05), the G2 ratchet, G3 and G4 (UCB and exact McNemar at the shared delta of 0.05, Bonferroni-split), G5 (at least 500 claims or 14 days) and G6 (e-process rollback).
- Thresholdout's noise, threshold and query budget (default 20 gate runs per holdout), and the rule that a spent holdout retires into training.
- The holdout share (30%, at least 100 claims), the ids kept out of training, and the rule that the loop never ships a best-effort candidate: if nothing passes, the champion stays.
- The gate pack (the floor sets) and the trusted-label rules of section 5.

No gate reads `Profile` or `Accelerator`. A test enforces it (`test_gate_is_tier_blind`, prereg HT5): the gate functions' signatures contain no tier parameter, and a search of the gate code for the tier types must return nothing.

### 4.2 Where extra capacity goes instead: before the gates, never inside them

A bigger tier trains `K` candidates (different seeds, and the next rungs of the mode ladder) and picks one by **internal cross-validation on the training labels**. Only the one selected candidate is presented to the gates, once, with its Bonferroni split unchanged. The holdout is never used to choose among the `K`. So the multiplicity cost of searching wider is paid inside the training data, and G3 and G4 keep exactly their stated error rates.

More seeds or folds are also used for **reporting**: the gate report of a larger tier records the spread of the `K` candidates on internal cross-validation. It is evidence for the reader and takes no part in the decision.

### 4.3 More trigger-scan tokens: additive, never a different test

The trigger scan (design 8.2) draws rare tokens, appends them to the G1 claims and requires the candidate to flip no more verdicts than the champion (`candidate_flips <= champion_flips`). Today it draws `TRIGGER_TOKENS = 3`.

- The first 3 tokens are drawn exactly as today (`rare_tokens(count, seed)` in `lumen_lab/adapter/gate.py` is a sequential draw from `random.Random(seed)`, so the first 3 tokens of a longer draw equal the 3-token draw for the same seed). Today's default seed is random per run (`secrets.randbits(32)`, recorded in the report, fixed with `--trigger-seed`), so "unchanged" means unchanged for any given seed, and the HT0 test fixes the seed.
- A larger tier extends the same stream to 12 or 48 tokens and requires the pass rule to hold **twice**: over the first 3 tokens, and over the whole extended set. A pass on the whole set alone does not imply a pass on the first 3 (a candidate could flip more on those 3 and fewer on the rest), so the gate checks both and reports both counts.
- A model that passed a larger tier's scan therefore passes the laptop's scan for the same seed. The reverse is not claimed: a laptop-scan pass is the minimum for any tier.
- The pass rule (candidate flips no more than the champion) does not change. More tokens can only tighten the gate, because the first condition is today's scan unchanged.

### 4.4 Rollback and the audit stay local

G6 and rollback run where the artefact serves, on that deployment's live audit labels, by a pointer swap. They do not depend on where the model was trained. A larger tier's adapter is rolled back by the same alarm as a smaller one.

## 5. Where training runs

Training runs on the deployment that owns the labels, because labels do not leave it (design section 8). A deployment's tier is the tier of the machine it runs on. A team with a stronger machine gets stronger training, and a client with only a laptop gets what the laptop gets.

### 5.1 One tier source for Rust and Python

`lumen_lab` does not re-implement detection. The Rust binary is the source of truth, and the new command

```
lumen profile --json
```

prints `{profile, source, accelerator, effective_class, envelope, base, settings}`. `lumen-lab learn` reads it (or `LUMEN_PROFILE` and `LUMEN_ACCEL` when the binary is absent in a research job) and takes every budget from it. The Python side adds only what Rust cannot see, the CUDA device list and VRAM from `torch`, and passes them back as `LUMEN_ACCEL` data so one record carries both.

### 5.2 Free compute for the research evaluation

The product trains on the user's own machine. The preregistered comparison needs a stronger machine than the laptop, with no paid GPU. The options, with their limits, come from `docs/plans/2026-12-multicloud-training.md` (figures read on 2026-12-16 from each service's own pages; that plan's table has the sources):

| Service | What it gives for free | Use here |
| --- | --- | --- |
| Kaggle | T4 x2 or one P100, about 30 hours a week, up to 12 hours a session, `kaggle kernels push` from the CLI | first choice for the GPU arms (T4 only, to keep the hardware class fixed, as that plan requires) |
| Modal (Starter) | $30 of credit a month, a T4 about $0.76 an hour with CPU and memory, so about 39 hours | second choice, unattended, behind a $30 spend limit set by the owner |
| Colab (free) | a T4 "when available", not guaranteed | gaps only, with the owner at the screen |
| GitHub-hosted runners | standard Linux runners for the CPU arms (the `capeval-linux` and `learnsim-linux` workflows already use them) | the `lite` and `standard` arms on CPU. Larger runners are a paid product (GitHub docs: available on the Team and Enterprise Cloud plans), so none is used |

Constraints that carry over from the multi-cloud plan, and bind this track:

- **Dev and train splits only; no dataset rows or weights committed.** Results files hold counts, scores and hashes.
- **Lower priority than the beat-the-market training.** That plan needs about 60 to 110 T4-hours before 2026-12-31. This track's GPU jobs are small by comparison (section 8 of the prereg estimates them) and run only on hours that plan's orchestrator marks spare.
- **The trainer of that plan does not read AggreFact.** The learn-sim S7 learner reads the gated dataset's claim text for the dev shards inside the job (the S7 addendum of `docs/prereg/2026-12-15-learn-sim.md`). Running it on Kaggle is **owner decision D1 (yes, 2026-12-17)**: the gated-dataset token sits in Kaggle's secret store and a dev read happens there, under the conditions of section 10. D1 is decided (section 10), so the GPU arms may run once the owner has stored the token in Kaggle's secret store and spare hours exist. Everything else (the CPU arms, the unit tests, the pins) needs neither.

### 5.3 Reproducibility rule

**The same tier, the same seed and the same inputs give the same result.** A *tier fingerprint* makes "same" checkable. It is the SHA-256 of the canonical JSON of:

```
{profile, accelerator.kind, accelerator.name, base_id, base_sha256, mode, rank, precision,
 batch, epochs, max_tokens, labels_cap, rehearsal_cap, K, trigger_tokens,
 torch_version, onnxruntime_version, deterministic_flags, data_sha256, seed}
```

- **CPU tiers.** On the same runner image, the same fingerprint gives bit-identical weights and gate reports. The existing CPU determinism of the trainer is a precondition the build proves (prereg P2, `test_cpu_two_runs_identical`) before anything else is claimed. Across CPUs of different instruction sets, bit-identity is not claimed, only the same gate decisions.
- **GPU tiers.** Strict deterministic algorithms are requested. When an operation has no deterministic kernel, the run records `nondeterministic_ops`. The claim for a GPU result is then: two runs with the same fingerprint, on the same GPU model, give the same gate decisions and a mean BAcc within 0.2 points. The prereg requires every GPU headline number to be run twice and to meet that. A GPU number from a different GPU model is a different fingerprint and is never pooled.
- **Every artefact records its fingerprint** in its `backend.json`, so a result can be reproduced from the artefact.

## 6. A model trained on one tier, served on another

An adapter trained on a larger tier is a normal artefact: merged weights exported to ONNX, pinned by content hash, loaded through the existing ONNX path (design 6.3, 6.13). What changes is a **serving check** before the champion pointer may move to it.

`backend.json` gains these fields: `trained_on` (profile and accelerator name), `base_id`, `base_sha256`, `mode`, `rank`, `precision`, `fingerprint`, `min_serving_class` and `resident_mb` (measured peak resident memory of the exported model, int8 or fp32, as exported).

A deployment accepts the artefact into **shadow** only if all of these hold:

1. `base_id` and its weights are present locally, or may be installed under the licence rules of section 3.2. A base that is research-only and not installed is refused.
2. `resident_mb` fits the deployment's serving memory budget for its profile. This is measured on export, not estimated from the parameter count.
3. A latency probe on the deployment (a fixed batch of the gate-pack claims) has p95 at or below the profile's `latency_budget_ms` share for the checker.
4. The deployment runs **its own** G1 and G2 on the artefact (the gate pack is the same on every tier) and its own G3 to G5 on its own holdout and live claims. The training machine's gate report is not accepted in place of this.

If any condition fails, the artefact is **refused with a reason code** (`base_missing`, `memory`, `latency`, `gate`), nothing is loaded, and the champion stays. This reuses the existing fallback of `Engine::served_verifier`, which returns the configured checker whenever the pinned hash does not match what is on disk. A smaller tier is never degraded by a bigger tier's artefact. It simply does not take it.

Opposite direction (a laptop-trained adapter served on a bigger machine) needs no check beyond the usual gates. A deployment that moves to a bigger tier may retrain on its existing labels, and the trusted labels carry over unchanged.

## 7. Safety summary

- Gates, Thresholdout, the holdout, the audit and rollback are tier-blind (section 4).
- A tier can only widen the search and the model, and everything it finds still goes through the same one-shot gates (4.2).
- Extra trigger tokens only tighten (4.3).
- A larger tier's artefact is accepted elsewhere only after that deployment's own gates pass (section 6).
- The `lite` entries are pinned by tests to today's behaviour (prereg HT0), so the floor cannot drift while a ceiling is built.

## 8. The tier layer beyond self-learning: inventory

Self-learning is the first consumer. The owner's rule covers the whole app, so each feature below reads the same tier and turns its own knob. Each becomes a track of its own, specified later. This section fixes only the contract: which knob, whether the laptop result stays byte-identical, and how a gain is measured. The rule for every row: `lite` output is unchanged (the prereg's HT0 applies to each).

| Feature | Where it lives | The knob a larger tier turns | `lite` byte-identical? | How a gain is measured |
| --- | --- | --- | --- | --- |
| Embedder (retrieval) | `lumen-models` (`bge-small-en-v1.5`, `granite-embedding-small-english-r2`, both 384-d) | a larger embedder (a base or large model); optional rerank-aware second embedding; GPU batching | yes, if `lite` keeps the shipped embedder and vector bits; a different embedder changes the index, so it is opt-in per collection, never swapped silently | retrieval recall and MRR on the committed dev sets (`benchmarks/`, the M49 protocol in ADR 0019), same questions, same corpus, per tier; paired bootstrap |
| Vector index and cache | `lumen-store`, `docs/scaling.md` (exact int8 scan in RAM; Qdrant backend) | larger in-memory index and cache; higher vector precision (`vector_bits` 8 to 16 or fp32); HNSW or Qdrant earlier; bigger embedding cache | yes at `lite`: the exact int8 scan and its settings are unchanged | the scaling table of `docs/scaling.md` extended with a per-tier column: p50 and p95 query latency, recall at fixed k, memory, at 1M chunks |
| Ingest | `lumen-ingest` | more parallel embedding and chunking workers, larger batches, GPU embedding; bounded by the tier's CPU budget | yes: the same chunks and the same vectors, only faster. The test is equality of the written index | chunks per second per tier on the `docs/scaling.md` corpus; equality of index checksum against `lite` |
| Re-ranking | `lumen-models`, re-rank step (`granite-reranker-english-r2`, `ms-marco-minilm-l6`) | a larger cross-encoder, a deeper candidate list before re-ranking, GPU inference | yes at `lite`: the default re-ranker and depth stay | answer-support and ranking metrics of the committed re-rank comparison (ADR 0019 protocol); latency and memory beside it |
| `lumen-verify` checker | `lumen-verify`, `assurance` levels (xsmall default, small with `high`) | a larger checker (`nli-deberta-v3-base`, `-large`) as a higher `assurance` level; cascade with the smaller one first | yes: `lite` keeps xsmall, and the cascade's cut-offs are unchanged; a larger checker is a new level, not a replacement | balanced accuracy on LLM-AggreFact dev and the swap and human floors, per checker, same claims; the `verify-accuracy` workflow plus the `verify-speed` cost |
| Answer composition | `lumen-llm`, the Ask path | longer evidence windows and more evidence passages in the prompt, more parallel claim checks, a larger hosted-model context; never a local LLM | yes at `lite`: window sizes and passage counts unchanged | answer faithfulness and abstention rates on the committed answer-quality set (`docs/prereg/2026-11-20-answer-quality.md` protocol), per tier, same questions |
| Server | `lumen-server` | more async workers and a larger request queue, more concurrent asks and ingest jobs, per-key rate limits sized to the tier | yes: responses are the same, only concurrency changes | throughput and p95 latency under the existing `load.yml` workflow at a fixed request mix, per tier |
| Self-learning (this document) | `lumen-lab learn`, `lumen learn` | section 3 | yes (prereg HT0) | the prereg |

Notes that bind every later track:

- **A tier's knob is a ceiling plus a default.** The feature defaults to the tier's setting and a deployment may pick a lower one.
- **A larger model is a new option, not a swap of the default.** The default of each tier below the one that unlocks it is unchanged. `lite` always keeps its shipped models.
- **One measurement rule for all features.** Each track writes its own preregistration before any data, names the tiers compared, runs them on the same data and splits, and states a rule that `lite` is unchanged. The statistics are those of the prereg in this PR (paired bootstrap for continuous metrics, exact McNemar for paired decisions).
- **Features combine through the tier.** The self-learning engine's trusted labels improve the checker, the re-ranker and the thresholds on every tier, and a stronger tier lets the same labels buy a stronger model. The combined effect is measured only after each feature has its own measured gain.

## 9. Planned measurements

| Id | What | Where |
| --- | --- | --- |
| PM-T1 | VRAM and host-RAM cut-offs of the effective class (2.2): peak GPU memory of the largest allowed job per class | build step, on a T4 |
| PM-T2 | Peak RAM, GPU memory and wall time of each tier's envelope (3.1), including the headroom under each RAM floor | build step; per tier |
| PM-T3 | Resident memory and latency of each base as an int8 or fp32 ONNX export (3.2, 6) | build step; per base |
| PM-T4 | Cost in T4-hours of each prereg arm, from a smoke run | before the first recorded GPU run |

## 10. Owner decisions

All three are decided (2026-12-17).

- **D1. Dev read on a free GPU service: YES (owner).** The GPU arms may read the gated AggreFact dev text inside a Kaggle job (dev shards only; no test or lock split). The owner stores the Hugging Face token in Kaggle's secret store (Notebook, Add-ons, Secrets) and attaches it to the kernel. Conditions that bind the build: the token never appears in the repository, in a kernel's source, in an output file or in a log; the kernel is private; AggreFact text and rows are never written to the kernel's outputs or logs (outputs hold counts, scores, hashes and fingerprints only, as in the prereg's reporting rule); each dev read is still logged in `benchmarks/aggrefact/reads.jsonl`. This extends the multi-cloud plan, whose trainer does not read AggreFact, to the learn-sim GPU arms only. Modal, Lightning and Colab are not covered by D1: a dev read there is a new owner decision.
- **D2. Licence cover for `nli-deberta-v3-base` and `-large`: YES (owner).** ADR 0019 is amended (dated 2026-12-17) to include both; its text for xsmall and small is kept as written. See section 3.2.
- **D3. The L3 version of H8: deferred, not dropped (decided by the orchestrator under the owner's delegation, 2026-12-17).** The roughly 17,800-training H8-L3 test is not run in this track. It runs only after HT1 (and the H2 re-run in it) shows an L3 adapter that beats its own base (`l1+l3` above `l1-base` by the H2 bar of 1.0 point) on at least one tier. Only then is a reduced H8-L3 preregistration written, before any H8-L3 data, with its size set by a power analysis from the measured effect and spread so that it spends the fewest Kaggle GPU hours that give the stated power. If no tier shows an L3 adapter beating its base, H8-L3 is not run and the report says so. The rule is in the prereg ("Deferred: H8-L3").

Nothing in this addendum needs a further owner action to start the build step.

## 11. Open items, each with its blocker

| Item | Blocker |
| --- | --- |
| GPU arms of the prereg | spare Kaggle T4 hours (D1 is decided) and the owner putting the token in Kaggle's secret store |
| H8-L3 | the HT1 result (D3 rule); then a reduced, power-analysed prereg |
| Fisher files for small, base and large | the build step (section 3.1), no owner action |
| GPU inference in a shipped binary | a CUDA-enabled ONNX Runtime build (section 2.2); the evaluation does not need it |
| The per-feature tracks of section 8 | each is a later session, planned after this one merges |

## 12. What the evaluation build added

The capability evaluation scores a second tier: `lumen-lab tiers arms` and `gates` write per-tier records, `lumen-lab capeval tiers` judges HT1 to HT5b from them, and `capeval verdict` prints the table. `capeval adapter --tier` runs the adapter comparison with a tier's learner; the default is `lite`. Commands are in `benchmarks/tiers/README.md`. No recorded run has been made. CPU runs are held to their tier's envelope and recorded as `does_not_fit` when they exceed it. The Fisher hashes are pinned and the preregistration has its dated addendum (`docs/prereg/2026-12-22-hardware-tiers-addendum-1.md`). Still open: the `lite` reproduction of H2 (P1), the recorded two-run identity (P2), the smoke timings (P3) and the Kaggle secret (P4). `benchmarks/tiers/preconditions.json` records their evidence, and a recorded run is refused until it is there. The CUDA path has not run.

