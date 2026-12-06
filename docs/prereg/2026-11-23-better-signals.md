# Pre-registration: better signals (M34, Phase 5)

- Date: 2026-11-23
- Status: registered after the check sets, the extended swap set and the dev control pool were built and mechanically validated, before any typed-guard code, any residual code, any backend export and any bake-off score exists. The rule author has seen counts and hashes of the check sets only, no item text; the guard code is written against the dev half alone.
- Spec: `docs/specs/phase-05-better-signals.md` (final, draft 4, sha256 `abdc39f6f5b083af171e8bd3f7dbe0600d80a1a03e85ec8ae21dbbe6aa0f9cef`), §4.2 to §4.8. Roadmap: Phase 5, frontier §4.4, T1.
- Deviations: logged at the end of this file, dated, with the reason. Nothing above the deviations section changes after this commit. Any analysis not listed here is labelled exploratory.

## 1. Typed guards (spec §4.2)

### Definitions (verbatim, as given to the check-set agents)

- *Number-unit mismatch*: the claim states a quantity of a thing, with or without a unit, and the evidence states the quantity of the same thing with a different value or a different unit that gives a different amount.
- *Date-version mismatch*: the claim dates an event or names a version, and the evidence dates the same event or names the version of the same thing differently.
- *Identifier-entity mismatch*: the claim names a code identifier, a person, an organisation, a product or a place, and the evidence names a different one in the same role.
- *Firing cases keep the sentence*: the claim repeats the evidence sentence's wording around the value, with at most a few words changed, dropped or reordered; only the value differs.
- *Holding case*: the claim and the evidence state the same value in a different format, the claim states a coarser or hedged form of the value ("about 500", "Python 3.12" for 3.12.1), or the evidence states other values that do not describe the same thing.

Agent brief and schema: `benchmarks/labels/guards/definition.md`, sha256 `c4cb26227d3da2ffcfb887ef7fb2b01ac2fffdb2a17065700e910b0117a80756`. The guard rules themselves (tokens, comparability, slot, matching, rival, 60% overlap, entity uniqueness, reasons) are frozen as written in spec §4.2.

### Check sets (label type: constructed, written by a model)

Nine context-isolated agents (three per file, no tools, no repository, no sight of each other's output), the same model family as the implementer. Raw files, committed in `5d45f92`:

| File | sha256 |
| --- | --- |
| `raw/numbers-1.jsonl` | `a51aef0be33d29eecdaf154ea548e14244d75209e759f059e459c97cde338e5d` |
| `raw/numbers-2.jsonl` | `5374ee644000814c6ad688edb6beb1243f04be35ad03ca5e1f9e22ca0e25014e` |
| `raw/numbers-3.jsonl` | `ad66753d305b234eb029a4e3347fb06c22949dd6d97ddfc2dc725d2db49f2bc1` |
| `raw/dates-1.jsonl` | `ddecf1b60dd9af6688ddab32f2bb48d84034e4b19c933b00b48ec9dad304b872` |
| `raw/dates-2.jsonl` | `159ab9399a9ce86bc412441940e4603322a390a1d366ae068eec76bbab16a34b` |
| `raw/dates-3.jsonl` | `a63baf23f8a8531115fa3608e3df8012929955ff9235eb2ee2b4bc9f6272ffe7` |
| `raw/identifiers-1.jsonl` | `d7b41e7f41a842eca44c5116f700a6cab9997266d592c5d33de16f8b8d9957af` |
| `raw/identifiers-2.jsonl` | `c0f05692a49b957261980c64332b0413804ec25739bf8d9592fb0a2d4b4e0789` |
| `raw/identifiers-3.jsonl` | `800b8b022fe06d469ecb0eb1c01fe366b0c7a0f90db8a5f07e535479a3b89e75` |

Built with `lumen-lab guards-set` (`python/lumen_lab/guardsets.py` at `c0ab229`, sha256 `2ffca265463ebcdb0879a1f4e503bc2f1544bd62f5bf9c803a402989fe9c7ff3`):

- Mechanical drops: invalid JSON, schema failure, duplicate claim and evidence, duplicate id.
- Clustering of main items: claims reduced to lowercased content stems with backticked, digit-bearing and capitalised tokens masked; union-find joins two items with Jaccard ≥ 0.6, or with the same agent and `group`.
- Split: seed `20261123`; a cluster is dev when `sha256("20261123:" + smallest id)` read as a 64-bit fraction is < 0.3, else test. Reworded items are kept apart as `split: reworded`.

| Built file | sha256 | Items | Drops | Clusters |
| --- | --- | --- | --- | --- |
| `numbers.jsonl` | `168dccc0802ee805b0c89c6f6367220cb7771b75894293499085efae6ce4c9f9` | 269 | 1 duplicate | 43 |
| `dates.jsonl` | `2c55c8d53cd8df0c39b0693df8e80236af556b5695a1d6f85932d188c68fb376` | 269 | 1 schema | 57 |
| `identifiers.jsonl` | `e6d2e2ea737de698022a0a411bf58bac78dae547ef985789429593ac820a056d` | 269 | 1 schema | 53 |

Counts (fire / hold):

| Kind | Dev | Test | Reworded (fire) |
| --- | --- | --- | --- |
| number | 23 / 16 | 36 / 44 | 15 |
| unit | 11 / 9 | 49 / 51 | 15 |
| date | 3 / 4 | 57 / 56 | 15 |
| version | 18 / 22 | 42 / 38 | 14 |
| entity | 6 / 7 | 55 / 53 | 13 |
| identifier | 15 / 10 | 45 / 50 | 15 |

No test cell is under 20, so no kind is underpowered. The date dev half is thin (7 items) because whole clusters fell to test; the registered rule produced it and it is kept.

### Acceptance

- Guard code is written against the dev half only. When it is frozen in a commit, `lumen-lab guards-check` reads the test half once and the reworded items once, and reports per kind the fire and hold rates with two-sided 95% Clopper-Pearson intervals (`stats.clopper_pearson`).
- A kind passes when the lower bound of its fire rate and the lower bound of its hold rate are both ≥ 80%, judged separately. A kind that fails ships off.
- The test half is not read again to tune; any later read is exploratory. A miss is reported as a miss.
- Reworded items are exploratory and are expected to hold by the 60% overlap rule.
- Entity is registered as likely to ship off.

Pass probabilities by exact binomial (minimum k is the smallest count whose lower bound is ≥ 0.8):

| Kind | Fire n, min k | P(pass fire) at 95% / 85% | Hold n, min k | P(pass hold) at 95% / 85% | Joint at 95% / 85% |
| --- | --- | --- | --- | --- | --- |
| number | 36, 34 | 0.732 / 0.078 | 44, 41 | 0.823 / 0.087 | 0.603 / 0.007 |
| unit | 49, 45 | 0.903 / 0.123 | 51, 47 | 0.890 / 0.102 | 0.803 / 0.013 |
| date | 57, 52 | 0.935 / 0.125 | 56, 51 | 0.940 / 0.136 | 0.879 / 0.017 |
| version | 42, 39 | 0.843 / 0.107 | 38, 36 | 0.704 / 0.062 | 0.594 / 0.007 |
| entity | 55, 50 | 0.944 / 0.148 | 53, 49 | 0.875 / 0.085 | 0.826 / 0.013 |
| identifier | 45, 42 | 0.813 / 0.078 | 50, 46 | 0.896 / 0.112 | 0.729 / 0.009 |

## 2. Backends and export (spec §4.3)

- Export downloads only the named files below at the pinned revision from the official Hugging Face repo, checks each file's SHA-256 against this table, never sets `trust_remote_code`, loads weights with `weights_only=True`, and exports ONNX opset 17.
- Memory: before export, free physical memory must be ≥ 2.5× the fp32 weight file. `minicheck-roberta-large` is exported first and its peak working set is recorded; if the peak exceeds 2.5× its weights, the factor is raised to the measured ratio. The two 435 M models (`minicheck-deberta-v3-large`, `factcg-deberta-v3-large`, 1.74 GB of weights each) need about 4.3 GB free and are expected to land on the owner list on this 5.8 GB laptop.
- Above 300 M parameters, fp32 and int8 dynamic files are both written; the bake-off runs fp32 when its peak fits under 3.5 GB, else int8. Parity on 200 non-RAGTruth pairs (100 owner-adjudicated claims and 100 dev items of the extended swap set): fp32 Spearman ≥ 0.99 against PyTorch; int8 used only if fp32 passed and int8 Spearman ≥ 0.98.
- Contamination: a card naming RAGTruth or LLM-AggreFact as training, tuning or model-selection data sets the flag. The three flags and each card hash are frozen in an addendum committed after the exports and before any bake-off score. A contaminated backend is reported, not ranked.
- The multilingual candidate is scored on English RAGTruth only; the language gate does not change.

### Upstream revisions and file hashes (queried 2026-11-23 from the Hugging Face API)

None of these repos is gated.

| Name | Repo @ revision | Licence | Files and sha256 |
| --- | --- | --- | --- |
| `nli-deberta-v3-xsmall` (incumbent, registry) | `Xenova/nli-deberta-v3-xsmall` @ `2a4f614a701367a02d51389039afc998faeda637` | Apache-2.0 (base model card) | `onnx/model_quantized.onnx` `3fac2500c45c75af42c7711de0d1b93d59577456100208be0dc1f9e8811946b6`; `onnx/model.onnx` `2fd05dda1dd5a078b85857dfa23b751a680d8cc621e2450ea6d50d028eaaf104` |
| `nli-deberta-v3-small` (registry) | `Xenova/nli-deberta-v3-small` @ `6bc2a55c7c0f7e2bc68de60bb248e523e2612abb` | Apache-2.0 (base model card) | `onnx/model_quantized.onnx` `4edae6adf6ef735d3983a052113e8a235da2e9ac6a6cadf33f3fc088117e6051`; `onnx/model.onnx` `59e082152f6e45f60be35ada23a4bfe57648ea8b7572c068916bec03ff1def11` |
| base cards | `cross-encoder/nli-deberta-v3-xsmall` @ `a150876415327c80daeff35ca6f68f5ed8cf5c24`; `cross-encoder/nli-deberta-v3-small` @ `fa2804872c3b4bd748f38c0185cc85775361e735` | Apache-2.0 | training data: SNLI, MultiNLI |
| `mdeberta-v3-base-xnli` (registry; the author ships `onnx/`) | `MoritzLaurer/mDeBERTa-v3-base-xnli-multilingual-nli-2mil7` @ `b5113eb38ab63efdd7f280f8c144ea8b13f978ce` | MIT | `onnx/model_quantized.onnx` `18307c3bcb5d896a624c077af061b259d341829f3d13c8b3d49a044e28d4fe6a`; `onnx/model.onnx` `e9238a33e07411eae1d1cef1d5f22e5f556717ce586c827581bb59598a45fe37`; `tokenizer.json` `e23095eb61ba944c7be3a5d3e8ec19e37ce7ced0daa03550bde03e83c21b3f8a`; `config.json` `bc7b85f164a17c1b007d87fb99d3676f4a4d2e6511d2288dd3f5334dc0f34e6b`; `README.md` `0784c14bc6eb570eaba78dc8c6bb3c437e88e38dbf064e98023f28ff19397205` |
| `minicheck-roberta-large` (export) | `lytang/MiniCheck-RoBERTa-Large` @ `74c8919647e61ed0f71bc177d94f10930f090068` | MIT | `pytorch_model.bin` `67af45a2d5a2706283821049232c7d7c81cea22e81dfdbb7097487a98bc61b53`; `config.json` `680d1963926c3fee862eea599ab6f00907e8b4e57de00c3a7055d23b443a15c4`; `tokenizer.json` `1f325de61b2d8f48f2580c234ef57f927ffb952ea8617a9820559ec6b7b687e5`; `README.md` `63b5beaa0368e5e6ea8f6c49687de301e1eedb935fbaa91a0bf47bb39eefbfa0` |
| `minicheck-deberta-v3-large` (export) | `lytang/MiniCheck-DeBERTa-v3-Large` @ `2f2d01a54fa022a7ffadb76260e1ea8bc88c82bb` | MIT | `pytorch_model.bin` `32ced784f4831d5f324a072e43b96d4072cac4bf41042bc42243605ffbbccbdf`; `config.json` `8a8eabb5f1bc47c9f221486964d208064f6649eafd6cf992020a200a4e1a4f8d`; `tokenizer.json` `8bfb874b90f3b3ea9481289bf351eef77462f0935f526ea107f53789708cc5d4`; `README.md` `b5b57b1ba37a3c7dde8b169b40ce12977679303e8507a6d5e3f8bf785c34e81d` |
| `hhem-2.1-open` (export, reported only) | `vectara/hallucination_evaluation_model` @ `de9a5e6ba9ba49531a022dba17e35ffeb2a6fad8` | Apache-2.0 | `model.safetensors` `634de18a38cf1e991c1acd0f7a9e0d30f7ea187fba42bb4798f862d3edd31e72`; `config.json` `773139fe764fe20e146ab14e627b188ccafae35f93cf6f5258dc6c237016b870`; `README.md` `85f87c95ca2ced124cc3a2f2ff27ea00874787d460b684ab12755b9eac0f677c` |
| HHEM tokenizer and config | `google/flan-t5-base` @ `7bcac572ce56db69c1ea7c8af255c5d7c9672fc2` | Apache-2.0 | `tokenizer.json` `fe2ebbbbde2985be723e0ce18217853e4020c5e9d35bd07be2c27ab9d3ead57a`; `config.json` `7c1853dbfa0e4aac093eb109a358b6ab25fe86b7c15185a91322f0ed26f0f940` |
| `factcg-deberta-v3-large` (export) | `yaxili96/FactCG-DeBERTa-v3-Large` @ `0430e3509dbd28d2dff7a117c0eae25359ff3e80` | MIT | `model.safetensors` `379a343d1ca25c9dfe24ae149f76cc958ea4f09c00dae88bd49bbbf58c749d5e`; `config.json` `6cd7a7f11c44516a4a8e4378514ee0c18e4bf5fa252857fd56254db2e4279184`; `tokenizer.json` `05402ffae6dd382a8491b1d29bfc139bec5d332662e86a026f433ce54c25c202`; `README.md` `133ac0d64db295f235264ec8faba70dc1de1509d04f433c2038388db4df7eb4e` |
| `minicheck-flan-t5-large` (skipped) | `lytang/MiniCheck-Flan-T5-Large` @ `96eafd01cee2d16cf81aaa2fb226b14f422a37b3` | MIT | `pytorch_model.bin` `41291881e13c6235ed47149cec903bee9493e45d9d7325587a9fa2e266c526c0` (3.13 GB): generative decoder, not run |

Expectations noted before any export: the HHEM card reports results on RAGTruth-QA and names no training data, so HHEM is treated as contaminated (reported only); the MiniCheck cards describe LLM-AggreFact as unseen in training, and the FactCG card names no training data. The addendum records the flags from the card paragraphs as `backend-export` copies them.

## 3. Extended swap set and T1 (spec §4.5)

- Generator: `python/lumen_lab/swapset.py` at `53932f3`, sha256 `29a90acc3bade7880fc58b649e984ae69c4c1920bc4cc4bb7bbf1694039f3b5d`, seed `20261123`, quotas 80 per swap construction and 60 per control construction.
- Output: `benchmarks/labels/claims-swaps-v2.jsonl`, 780 items, sha256 `1502f1b4f4bb9ab6499f3334f1e7168aa535d0b6f738f3a976be8e5b1c54180f`. Label type: constructed. Split 30% dev / 70% test by seeded hash of the source document.

| Construction | Dev | Test |
| --- | --- | --- |
| number-near | 25 | 55 |
| number-scale | 33 | 47 |
| unit | 33 | 47 |
| date | 26 | 54 |
| version | 36 | 44 |
| name-near | 20 | 60 |
| exact | 22 | 38 |
| format-number | 18 | 42 |
| format-date | 13 | 47 |
| format-version | 14 | 46 |
| trim | 16 | 44 |

- Systems, all on `nli-deberta-v3-xsmall`: (a) `legacy`, the Phase 4 default path; (b) (a) plus typed guards; (c) (b) plus the kept residual components.
- Measures on the test half: catch rate = share of swaps whose verdict is `contradicted` or `unsupported`; false-reject rate = share of controls whose verdict is not `supported`. Per construction first, with 95% intervals by bootstrap over source documents (2,000 resamples, seed 7). Pooled catch rate = unweighted mean of the six swap constructions over items with `rival_in_premise` false; pooled false-reject rate = unweighted mean of the five controls. In-context swaps (`rival_in_premise` true) are their own row and are expected to be missed by every system.
- No-rise rule: the paired difference of pooled false-reject rates is ≤ 1 point at the point and ≤ 2 points at the upper bound of its paired document-bootstrap interval.
- T1 is met by system S when S's pooled catch rate is ≥ 90% (point), S beats (a) by the document-level sign test at one-sided p < 0.05, and S against (a) meets the no-rise rule. Reported for the shipped system as met or missed.

## 4. Information residual and substitution flag (spec §4.6)

- Evidence: the single best span (`evidence.first()`). Token states: bge-small-en-v1.5 last hidden state, `[CLS]` and `[SEP]` removed, L2-normalised. Mass uniform over content wordpieces. Cost `1 − cos`. Unbalanced Sinkhorn, KL on both marginals, ε = 0.05, τ = 1.0, 200 iterations or change < 1e-6, log space. `R = Σ_j w_j · max(0, 1 − (T𝟙)_j / w_j)`.
- Flag: a claim wordpiece absent from the premise sends most mass to a premise wordpiece absent from the claim, both in digit words or both in capitalised words, cosine ≥ 0.5.
- Dev control pool: `swapset --pool`, written to the ignored `python/runs/swaps/claims-swaps-v2-pool.jsonl`, 10,473 items, sha256 `e7a35f8bf2ff4e1d1b5f6d08ba122a77d5446086af6d013122d66d2eb11c1746`: exact 5,573, trim 4,195, format-number 560, format-version 140, format-date 5.
- r*: the smallest R at which the unweighted mean, over control constructions with at least 50 pool items (exact, trim, format-number, format-version), of the pool share with R > r* is ≤ 0.5%. format-date (5 items) is listed with its own share. A bootstrap interval for r* is reported. Fixed before the test half is read.
- Systems: (c1) = (b) plus the flag; (c2) = (b) plus R > r*. A raised signal turns `supported` or `partial` into `contradicted`.
- Kill rule, each component separately on the test half: kept only if the exact one-sided document-level sign test (each document a win, a loss or a dropped tie by caught-swap counts against (b)) gives p < 0.05 and it meets the no-rise rule against (b). If both fail, `residual.py` and its tests are deleted and frontier §4.4 is marked tested and dropped. A kept component is ported to Rust with parity on the test half (R within 1e-4, identical flags).

## 5. Bake-off v2 (spec §4.4)

- Order: typed guards frozen and `guards-check` run before the fit sample is read. Run once; later fixes are exploratory.
- Sample: one read of the fit split through `reference.export` (purpose "bake-off v2: backend ranking, guards and combiner", milestone M34), logged in `benchmarks/reference/ragtruth-qa.reads.jsonl`. Fit groups ordered by `sha256("M34" + group key)`, whole groups taken while the total stays ≤ 200 answers. Answer ids, group count and their hash go to `benchmarks/bakeoff-v2/sample.json`. Calibration and lock splits are never read.
- Power: the minimum detectable AUROC gain is computed from the sample's group count by cluster bootstrap of xsmall against itself with independent noise matched to M32's spread, before any other backend is scored. No change is the expected outcome.
- Path: `lumen verify --batch --backend <name>` with the shipped premise selection and default preset; the same premises for every backend; lexical score from `--backend lexical`.
- Budget: the first 20 answers project wall time; over 8 hours, the backend runs on the largest prefix of whole 50-answer blocks that fits, is reported beside xsmall on that prefix and is not eligible for the default.
- Metrics: positive class = RAGTruth-unsupported sentence; score = 1 − sentence score. Sentence AUROC (ties half) and AURC (tied scores grouped), points and 95% cluster-bootstrap intervals over groups (2,000 resamples, seed 7); guarded AUROC; paired differences against xsmall on the same resamples; p50 and p95 ms per request, sentences per second, peak working set, disk size, fp32 or int8. Missing scores are counted, scored 0 and kept.
- Typed-guard false fires: share of human-supported sentences fired on, with a Wilson interval; fired sentences to `benchmarks/bakeoff-v2/fired.jsonl`. If the point exceeds 2%, kinds are disabled one at a time, most false fires first, until ≤ 2%; disabled kinds ship off. No rule changes in response.
- Human sanity check on `claims-human-adjudicated.jsonl` (100 claims): exploratory, ranks nothing.
- Label types: fit-sample numbers "human-labelled (RAGTruth annotators), fit split, registered sample"; human-claim numbers "human-labelled (owner, adjudicated), exploratory"; latency and RAM "measured".

## 6. Default-backend rule (spec §4.7)

1. Eligible by source: `nli-deberta-v3-small` only. `nli-deberta-v3-xsmall` is the incumbent. `mdeberta-v3-base-xnli` is reported only. k is expected to be 1.
2. Eligible by result: training data disclosed and free of RAGTruth and LLM-AggreFact; whole sample run; peak working set ≤ 2.0 GB; per-request p50 ≤ 4× xsmall's on the same sample.
3. Pick: highest fit-sample sentence AUROC point among backends eligible by both.
4. Replace only if the lower bound of the paired AUROC gain over xsmall at two-sided level 1 − 0.05/k is above 0 and the AURC point is not higher. Otherwise xsmall stays.
5. An exported clean backend that meets step 2 and would pass step 4 alone (k counting it) is recorded as "wins pending publication"; publishing is an owner decision.
6. A new default takes its margin from `margin.py` on the owner's dev claims (used before; the devlog says so).

## 7. Monotone combiner (spec §4.8)

`p = σ(b + a_s·s + a_l·l − a_r·R)`, every `a ≥ 0`, R only if kept. Fired sentences get `p = 0` and are left out of the fit; the count per fold is reported. Projected gradient descent on mean log loss plus L2 0.01 on the `a` weights, zero start, step 0.5, 2,000 iterations or loss change < 1e-9. 5-fold cross-validation by RAGTruth group, folds in the §4.4 group order; out-of-fold AUROC and AURC with cluster-bootstrap intervals against the backend score alone. Fitted on xsmall's scores, and on a new default's if one is adopted. Final weights to `benchmarks/bakeoff-v2/combiner.json`. Exploratory; not in the runtime this phase.

## Deviations

Each was fixed before the bake-off sample's first score was read.

- §2: per-backend thresholds come from the existing `Tuning` struct in `backend.json` instead of a new type; `--backend` is an alias of the older `--verifier` flag.
- §4: "content wordpiece" means a wordpiece whose word contains a digit, or is longer than two characters and is neither a stopword nor a negation in `python/lumen_lab/residual.py`. The residual needs the `channels` extra (`uv run --extra channels`).
- §5: `lumen verify` has no `--batch` flag; JSONL input is batched by default, so the runner calls `lumen verify <requests> --backend <name>` (`benchmarks/bakeoff-v2/run.ps1`).
- §5: the sample stops at the first group that would take the total above 200 answers instead of skipping it and trying later groups.
- §5: "independent noise matched to M32's spread" is implemented as Gaussian noise with σ equal to the SD of xsmall's sentence scores on the sample; the paired SD is the 95% bootstrap interval width divided by 3.92, and the MDE is (z at 1 − 0.05/2k + z at 0.8) times that SD.
- §5: guarded AUROC scores a fired sentence 0; a sentence the backend returns as not checkable or without a numeric score counts as missing and is scored 0.

## Addendum A: exports and contamination flags (2026-11-23, before any bake-off score)

`lumen-lab backend-export --name all` ran once. The RAM gate refused all four exports before any weight download: free RAM was 1.36 GB, below 2.5x the fp32 weights for every candidate (minicheck-roberta-large 3.55 GB, minicheck-deberta-v3-large 4.35 GB, factcg-deberta-v3-large 4.35 GB, hhem-2.1-open 2.48 GB). The outcome is in `benchmarks/bakeoff-v2/exports.json`. These exports go to the owner list; this laptop has 5.8 GB in total, so the two 435 M models cannot pass the gate here at all.

Only the model cards were fetched, each checked against its pinned SHA-256. Flags, set by reading the card paragraphs:

| Backend | Card SHA-256 | Mentions | Contaminated | Reason |
| --- | --- | --- | --- | --- |
| minicheck-roberta-large | `63b5beaa…bfa0` | aggrefact | no | LLM-AggreFact named only as an evaluation set unseen in training |
| minicheck-deberta-v3-large | `b5b57b1b…481d` | aggrefact | no | as above |
| factcg-deberta-v3-large | `133ac0d6…eb4e` | none | no | names neither benchmark |
| hhem-2.1-open | `85f87c95…677c` | ragtruth, aggrefact | yes | reports RAGTruth-QA and RAGTruth-Summ results; training data undisclosed |

The bake-off therefore scores lexical, nli-deberta-v3-xsmall, nli-deberta-v3-small and mdeberta-v3-base-xnli (the upstream ships ONNX, so it needs no export; English only).

## Addendum B: residual threshold and outcome (2026-11-23)

Deviation, made after the dev pool was scored and before the test half was read: R is undefined for a row without an evidence span and such rows are left out. Under the literal rule every spanless row scored R = 1; the pool had 305 of them, all `unsupported` controls, which pushed r* to 1.0 and made (c2) a no-op by construction. Every `supported` or `partial` row has a span, so the change only removes rows the raised signal could never act on. With it, 10,168 pool rows have a span and r* = 0.219551 (bootstrap interval [0.18147, 0.219551]); `benchmarks/results/residual-threshold.json`.

Outcome on the test half (`benchmarks/results/swap-t1.md`, verifier xsmall, constructed): (c1) caught more swaps than (b), 19 documents to 0, p < 0.0001, but raised the false-reject rate by 9.2 points (upper bound 13.8), so it fails the no-rise rule. (c2) changed no verdict, 0 to 0, p = 1. Both components fail the kill rule: `residual.py` and its tests are deleted and frontier §4.4 is tested and dropped. No system meets T1.

## Results note: bake-off v2 (2026-11-24)

Read once, on the registered sample of the fit split (`benchmarks/bakeoff-v2/sample.json`): 198 answers, 33 question groups, 1,265 sentences, 94 unsupported, 8 sentences missing per backend. Label type: human-labelled (RAGTruth annotators). The calibration and lock splits were not read.

- Section 5: sentence AUROC `xsmall` 0.720 [0.679, 0.768], `small` 0.745 [0.699, 0.793], `lexical` 0.708 [0.636, 0.766]. Gain of `small` over `xsmall` 0.025 [-0.016, 0.071]; AURC change -0.003 [-0.009, 0.002]. MDE from `bakeoff-power` 0.075.
- Typed-guard false fires: 5 of 1,163 human-supported sentences (0.43% [0.18, 1.00]) for both NLI backends, within the 2% limit.
- Section 6: `small` passes the RAM and speed checks (peak 0.69 GB; p50 5,635.0 ms against 13,103.2 ms allowed) and fails step 4 (lower bound -0.016). `xsmall` stays the default; no configuration changed.
- Section 7: the combiner (bias 2.057, weights 0.643 NLI and 0.386 lexical) reached an out-of-fold AUROC of 0.704 [0.659, 0.753], below `xsmall` with guards at 0.718. Exploratory; not adopted.

Not run: `mdeberta` and HHEM. HHEM's training data overlaps RAGTruth, and its export, like the other candidates beyond `small`, needs more free RAM than the laptop had. Full numbers are in `benchmarks/bakeoff-v2/report.md` and ledger rows 38 to 44.

## Addendum C: exports and mdeberta off the laptop (2026-12-06, M48)

The laptop never had the free RAM, so `machine-checks.yml` ran both on a 16 GB GitHub runner (run 47701933089). `backend-export` exported all four candidates and each loaded in `lumen verify` on one constructed request; `exports.json` now holds their records, and the contamination flags match Addendum A. Getting there took three fixes: `onnxscript` for torch's ONNX exporter, the tied T5 encoder embedding for HHEM, and the TorchScript exporter for HHEM. The exports are not scored.

`mdeberta-v3-base-xnli` was scored once on the registered sample, rebuilt from a logged fit read (milestone M48) with the same sha256. It needed a fix first: `lumen-models` missed the entailment label when it is listed first in `id2label`, so the registry model had never loaded. Sentence AUROC 0.719 [0.670, 0.774], AURC 0.032 [0.018, 0.050], reported only and unpaired against xsmall's 0.720, since xsmall was not rerun. An earlier attempt, run 47701026088, made the same fit read and stopped at that load error before scoring; its log entries stayed on the runner and are recorded in `docs/devlog/M48.md`. Full numbers are in `benchmarks/bakeoff-v2/mdeberta/`. No calibration or lock split was read.

