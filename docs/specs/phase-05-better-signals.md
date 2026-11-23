# Phase 5 specification: better signals

Status: draft 4 (final). Roadmap: `docs/strategy/roadmap.md` revision 4, Phase 5 (§6), backends (§4.4), T1 (§7). Frontier: `docs/strategy/frontier.md` §4.3, §4.4. Format: `docs/verify-format.md` (`lumen-verify/0.1`). Reference data: `docs/specs/phase-03-reference-data.md`. Review: `docs/specs/phase-05-better-signals-review.md`.

## 1. Problem

Coverage at a fixed risk is set by how well the support score ranks good sentences above bad ones (frontier §4.3). On the RAGTruth QA fit split the shipped verifier, `nli-deberta-v3-xsmall`, reaches a sentence AUROC of 0.764 [0.738, 0.788] and the lexical baseline 0.747 (M32). Four gaps keep it there:

1. **Typed swaps pass.** `claims.rs::guard` catches a one-word swap only when the claim, minus that word, is a contiguous copy of the top evidence span, and `contradiction_cited` catches number conflicts only when the claim and the passage share a number shape. A unit change ("512 MB" for "512 KB"), a date or version change ("Rust 1.70" for "Rust 1.75"), an identifier change (`spawn_blocking` for `spawn_local`) inside a sentence that is not a contiguous copy (a clause dropped, words reordered, two values changed) is judged by the NLI model alone, and small NLI models are known to miss these. Swaps inside a free paraphrase, where little of the evidence wording survives, are out of reach of any rule in this phase (§4.2, "Limits").
2. **One backend, fixed.** The verifier is chosen from a two-entry registry of Xenova ONNX exports. Stronger public checkers (HHEM-2.1-open, MiniCheck, FactCG, a multilingual NLI) cannot be tried without code changes, and nobody records what data they were trained on.
3. **No comparison on our data.** The M18 bake-off scored three verifiers on 106 constructed swaps. Nothing compares backends on human-labelled answers by AUROC and risk-coverage, with the latency and memory they cost on this laptop.
4. **Signals are not combined.** The NLI score, the lexical score and the guards are used one after another by hand-set rules. Nothing fits a combination, and nothing checks that the combination keeps "more evidence, more support".

## 2. Requirements

- **R1. Typed guards.** Three guards, each a pure function of the claim and the evidence spans its check already holds: numbers with units, dates with versions, identifiers with entities. A guard that fires turns a `supported`, `uncertain` or `partial` sentence into `contradicted` with its own reason. Format variants of the same value ("1,000" and "1000", "5 January 2020" and "2020-01-05", "v1.2" and "1.2.0", "3 million" and "3,000,000"), a coarser value ("Python 3.12" for "3.12.1") and a hedged value ("about 500") never fire.
- **R2. Check sets registered first.** Each guard has a check set of firing cases (a true mismatch) and holding cases (a format variant or an unrelated value). The sets are written by context-isolated agents from the written definitions in §4.2 alone, hashed and committed in a pre-registration before any guard code is written. Each value kind must fire on ≥ 95% of its firing cases and hold on ≥ 95% of its holding cases on the test half, as point targets with the interval reported (§4.2, "Acceptance").
- **R3. Information residual.** The frontier §4.4 residual R and substitution flag are computed over bge-small token states. They are built first as a lab stage in Python and judged separately. They enter the Rust runtime only if they pass the kill rule (§4.6); otherwise the stage is deleted and the drop is documented.
- **R4. Pluggable backends.** `lumen verify --backend <name>` and `lumen serve --backend <name>` select a verifier backend. A backend is either a registry entry pulled from its source or a local directory written by `lumen-lab backend-export`. Every backend records its licence, source URL, upstream revision, upstream file hashes, ONNX hash, its own thresholds and margin, and a training-data record copied from the pinned model card.
- **R5. Bake-off v2.** Every backend that loads on this laptop is scored once, after the typed guards are frozen, on a registered sample of the fit split with the shipped verification path: sentence AUROC and the area under the sentence risk-coverage curve (AURC), each with a group cluster bootstrap interval, plus per-request p50 and p95 latency and peak working set. Every fit read is logged. Calibration and lock are never read.
- **R6. Contamination.** A backend whose training or model selection used RAGTruth, or whose card does not say what it used, is reported on the fit sample but not ranked there. Its scores on the owner's 100 adjudicated claims are reported as an exploratory sanity check with intervals, not as a ranking.
- **R7. Default rule registered first.** The rule that picks the default backend (§4.7), with the eligible backends named, is committed in the pre-registration before any bake-off score exists, and is applied as written.
- **R8. Monotone combiner.** A logistic combiner over the backend score, the lexical score, the guard flag and, if kept, R, with sign constraints that make it monotone in each signal, fitted on the fit sample and evaluated by group cross-validation. Exploratory: the same sample also selects the backend.
- **R9. T1.** Swap catch rate ≥ 90% with no rise in false rejects on supported constructed claims, on an extended constructed swap set built by a registered rule that shares no code with the guards (§4.5). Kill rule: if the residual adds nothing over the typed guards, it is dropped and the guards are kept.
- **R10. No regression outside the change.** `--assurance exact` reports are byte-identical. The `local_only`, `no_llm` and zero-request tests stay. No LLM runs. The quality gate passes without re-baselining. Typed guards fire on at most 2% of the fit sample's human-supported sentences, with a registered action if they do not (§4.4). The Phase 4 steps are byte-identical, so `legacy` rows equal the Phase 4 path.

## 3. Current architecture

- `lumen-verify/src/check.rs`: `Checker::check` prepares the request, builds a corpus, and judges each sentence with `contradiction_cited(...)` or `guard(assess_cited(...))`. `verdict` and `reasons` turn a `ClaimCheck` into a `SentenceReport`: `Entailed` at or above the supported threshold is `supported`, below it `uncertain`; `Partial` is `partial`; `Contradicted` is `contradicted`; the rest `unsupported`. `claims.rs::thresholds(verifier_id)` gives 0.5 supported and 0.2 partial for every non-lexical verifier. The batched path runs the judge twice, first with a `Recorder` that collects the (premise, claim) pairs, then with `Prefetched` scores.
- `lumen-verify/src/claims.rs`: premises are passage sentences of at least 12 characters; `closest` keeps the 3 with the highest lexical overlap, `windows` adds adjacent-sentence windows under 600 characters only when no single sentence covers the claim, and the verifier's best entailment over them is the score. `ClaimCheck.evidence` holds every chosen premise at or above the partial threshold, best first. `guard` reads only `evidence.first()` and adds `Contradiction::{Number, Entity, Negation}` through `swapped` (a contiguous copy with one word changed) and `flipped`; `unmatched` lists names and numbers the support does not mention and turns `supported` into `partial`. `NUMBER_WORDS` (zero to twelve) feeds `is_number_token`, which `swapped`, `guard` and `unmatched` share.
- `lumen-verify/src/margin.rs`: `for_backend(name)` returns the lexical margin for `lexical` and the NLI margin for every other name. `language.rs`: `is_english` gates checking; other languages get `unsupported_language`.
- `lumen-verify/src/format.rs`: `Reason` is an ordered enum (`NumberMismatch`, `EntityMismatch`, `NegationMismatch` and others). `VerifierInfo` carries `name`, `backend`, `backend_sha256`.
- `lumen-core/src/traits.rs`: `Verifier { id, entailment(claim, premises), entailment_pairs }`.
- `lumen-models/src/registry.rs`: `Spec {id, repo, revision, kind, dim, query_prefix, weights}`; `load_verifier`, `open_verifier`, `verifier_weights`, `pull`. `load_embedder` already accepts a local `onnx:<dir>`.
- `lumen-models/src/onnx.rs`: `Encoder` loads `model.onnx` and `tokenizer.json` with the tokenizer's default truncation (longest first, 512 tokens); `OnnxNli` reads the entailment index from `config.json` `id2label` and feeds (premise, claim) pairs; `OnnxEmbedder::embed` returns the first-token state, normalised.
- `lumen-cli`: `verify --verifier`, `verify --batch` (prints per-request p50 and p95 ms), `lab verify-bench <claims> --verifiers ... --out` (scores labelled claims in the `claims-swaps.jsonl` schema and writes a guarded row and an `unguarded` row per item).
- `python/lumen_lab/reference.py`: logged `export` of a split, `groups`, `request`, `answers`, `sentence_auroc`, `estimate` (group cluster bootstrap), `baseline`. `margin.py` picks the uncertainty margin on the owner's dev claims. `stats.py` has `wilson`, `sign_test`, `cluster_bootstrap`, `paired` and the one-sided `clopper_pearson_upper`.
- `benchmarks/labels/claims-swaps.jsonl` (106 constructed items) has been read in M16–M18 and in the audit, so it is not a clean test of anything new.

## 4. Proposed design

### 4.1 Where the new signals sit

Order inside `judge` for one sentence, default preset:

1. `contradiction_cited` as today.
2. `assess_cited` with the selected backend, as today.
3. `guard` as today (`swapped`, `flipped`, `unmatched`).
4. **New** `typed::check(&check.sentence, &check.evidence, glossary)` over the evidence spans the check already holds, best first. It scores no new pair, so the `Recorder` pair set and every backend call are unchanged. The first firing span wins.
5. Lab only until §4.6 decides: residual R and the substitution flag.

A typed guard fires only on a sentence whose status after step 3 is `Entailed` or `Partial` (verdict `supported`, `uncertain` or `partial`); it skips `Quoted` sentences, as `guard` does, and never rescues a sentence. It sets `ClaimStatus::Contradicted`, so the verdict is `contradicted`, pushes its `Contradiction` kind and adds its reason. Steps 1–3 do not change: no table or helper they use is edited. The sentence `score` stays the backend's score, so AUROC measured on scores alone does not see the guards; the bake-off also reports the AUROC of the guarded score, where a fired sentence scores 0.

`lab verify-bench` writes three rows per item: `<id>` (default path with typed guards), `<id> legacy` (steps 1–3 only, the Phase 4 path) and `<id> unguarded` (as today). `Checker` gains a library-only field `typed: bool`, true by default, that `bench.rs` sets to false for the `legacy` row; no CLI flag, request field or `serve` option exposes it.

### 4.2 Typed guards

Module `crates/lumen-verify/src/typed.rs`. Pure functions, no model, no dependency beyond `regex`, which the crate already has. It has its own word tables; `claims.rs::NUMBER_WORDS` is not touched.

**Tokens.** The claim and each evidence span are scanned left to right into typed values. A value has a kind, a normal form and a byte span. Identifiers are extracted first, and numbers, dates and versions are not looked for inside an identifier's span.

- **Number with unit.** A number is ASCII digits with optional `,` thousands groups (exactly three digits per group), an optional decimal part, an optional leading sign, or one of the words zero to twenty or thirty to ninety by ten (`typed.rs`'s own table). A following `hundred`, `thousand`, `million` or `billion` multiplies the value (`3 million` is 3,000,000). An ordinal (`5th`, `fifth`) is a number with unit `none`. Percent `%` and the word `percent` attach as unit `%`. A unit is the next token, matched case-insensitively against a fixed table of dimension and scale: bytes (`b`, `byte(s)`, `kb`, `kib`, `mb`, `mib`, `gb`, `gib`, `tb`, `tib`), time (`ns`, `µs`/`us`, `ms`, `sec(s)`, `second(s)`, `minute(s)`, `min`, `hour(s)`, `day(s)`, `week(s)`, `month(s)`, `year(s)`), length (`mm`, `cm`, `km`, `metre(s)`, `meter(s)`, `inch(es)`, `ft`, `mile(s)`), mass (`kg`, `gram(s)`, `lb(s)`), money (prefix `$`, `€`, `£` or suffix `usd`, `eur`, `gbp`, `dollar(s)`), and `x`/`times`. A number with no table unit has unit `none` and a **head**: the stem of the next word that is not a stop word, a number or punctuation, within two words (`4 worker threads` has head `worker`; a number at the end of a clause has no head). The normal form is the value in the dimension's base unit as an `f64`, with the dimension, or the value with the head. `month` and `year` have no fixed length in days, so they convert to nothing: a month or year value is compared only with a value in the same unit, and `1 year` against `12 months` is never compared. Decimal and binary byte prefixes are different scales (`kb` 1000, `kib` 1024); byte units match case-insensitively, so `Mb` reads as megabytes. Ambiguous single letters (`m`, `s`, `h`, `g`, `b`) are not units.
- **Hedged.** A claim number preceded by `about`, `around`, `approximately`, `roughly`, `nearly`, `almost`, `over`, `under`, `more than`, `less than`, `at least`, `at most`, `up to` or `~` is not compared; it is left to `unmatched`.
- **Date.** ISO `YYYY-MM-DD`, `D Month YYYY`, `Month D, YYYY`, `Month YYYY`, `Month D`, and a bare four-digit year `1900`–`2099` only when it follows `in`, `since`, `by`, `from`, `until`, `before`, `after`, `during`, `of` or a month, or ends its clause. Any other four-digit number is a number (`1999 users` is a number with head `user`). A year followed by `edition` is a version. Month names and three-letter abbreviations, English only. Normal form: (year?, month?, day?).
- **Version.** `v` or `V` followed by digits and dots, a dotted number with two or more dots, or a dotted number or a year after the words `version`, `release`, `edition` or a capitalised name (`Rust 1.75`, `Python 3.12`, `Rust 2021 edition`). Normal form: the digit list with trailing zero components removed (`1.2.0` equals `1.2`). A claim version whose digit list is a prefix of the evidence version's is matched (`3.12` against `3.12.1`); the reverse is not.
- **Identifier.** A backticked span; a token with `::`, `_` between letters, `()` suffix, `/` or `\` path separators or a `.` between letters and a known file extension; a camel-case token with an inner capital; a token of two or more capitals and digits (`E0425`, `HTTP2`). Normal form: the exact string without backticks, trailing `()` and edge punctuation. Case-sensitive.
- **Entity.** A capitalised word that is not sentence-initial and not a month, or a run of them (`is_name` today), plus a sentence-initial capitalised word that also appears capitalised mid-sentence in the evidence. Normal form: the run lowercased with a final possessive `'s` removed.

**Comparable.** Two values are comparable when they have the same kind and, for numbers, the same dimension, or unit `none` on both sides with the same head. Numbers with unit `none` and no head are never compared. Dates, versions, identifiers and entities are comparable only when they hold the same **slot**: the nearest content word before them (after them, when nothing comes before) has the same stem on both sides (`spawn_local` in "call `spawn_local` to" and `spawn_blocking` in "call `spawn_blocking` to"; `1.75` in "Rust 1.75" and `1.70` in "Rust 1.70", but not `3.12` in "Python 3.12").

**Matched.** Matching is judged against the union of all evidence spans the check holds. A claim value is matched when some value in any span comparable with it is equal in normal form: numbers within a relative 1e-9, dates on every component both state, versions equal, identifiers equal as strings, entities equal or one a whole-word prefix or suffix of the other ("Foundation", "Rust Foundation"), or equal after the glossary. A claim value inside a range the evidence states ("2 to 4 MB") is matched; a claim range is matched when either endpoint is.

**Firing.** For each claim value matched in no span, the guard looks for a **rival**: a value in some span, comparable with it, that equals no claim value. The guard fires when a rival exists and at least 60% of the claim's content stems outside its typed values appear in the span that holds the rival (`CONSISTENCY_OVERLAP`, reused). An entity fires only when the claim has exactly one unmatched entity and the rival's span has exactly one entity that matches no claim entity. Reasons:

| Kind | Fires as | Reason |
| --- | --- | --- |
| number, same unit or same head | value differs | `number_mismatch` |
| number, same dimension, different unit | value in base unit differs | `unit_mismatch` |
| date | a component both state differs | `date_mismatch` |
| version | normal forms differ | `version_mismatch` |
| identifier | strings differ | `identifier_mismatch` |
| entity | normalised runs differ | `entity_mismatch` |

`unit_mismatch`, `date_mismatch`, `version_mismatch` and `identifier_mismatch` are new `Reason` variants, added after `NegationMismatch` in the enum, so the existing order of reasons is kept. Each maps to a new `Contradiction` kind with the same name.

**Not fired.** A claim value with no rival is left to `unmatched` (partial) as today. A sentence below the partial threshold is left as it is.

**Limits.** The 60% overlap means a claim that keeps the value's context but rewords most of the sentence does not fire. This is deliberate: without it, any second number in a passage would be a rival. Free paraphrase is left to the backend, and §1 claims nothing more.

**Glossary.** `--glossary <file.tsv>` on `verify`, `serve` and `query` loads alias pairs (`alias<TAB>canonical`, UTF-8, `#` lines skipped). The identifier and entity guards treat an alias as equal to its canonical. No glossary ships by default. The request format does not change.

**Definitions given to the check-set agents.** The prereg copies these, verbatim, and the agents see nothing else:

- *Number-unit mismatch*: the claim states a quantity of a thing, with or without a unit, and the evidence states the quantity of the same thing with a different value or a different unit that gives a different amount.
- *Date-version mismatch*: the claim dates an event or names a version, and the evidence dates the same event or names the version of the same thing differently.
- *Identifier-entity mismatch*: the claim names a code identifier, a person, an organisation, a product or a place, and the evidence names a different one in the same role.
- *Firing cases keep the sentence*: the claim repeats the evidence sentence's wording around the value, with at most a few words changed, dropped or reordered; only the value differs.
- *Holding case*: the claim and the evidence state the same value in a different format, the claim states a coarser or hedged form of the value ("about 500", "Python 3.12" for 3.12.1), or the evidence states other values that do not describe the same thing.

**Check sets.** One JSONL per guard under `benchmarks/labels/guards/`: `numbers.jsonl` (kinds `number`, `unit`), `dates.jsonl` (kinds `date`, `version`), `identifiers.jsonl` (kinds `identifier`, `entity`). Each item `{id, group, kind, claim, evidence, expect: "fire" | "hold", note}`, where `group` names the template the agent used, so near-copies share a group. Three agents per guard file, each with no tools, no repository access and no sight of the others' output, write 40 firing and 40 holding items split evenly between the file's two kinds, from the definition and the schema alone; items that are exact duplicates or fail the schema are dropped mechanically. Each agent also writes 10 **reworded** firing items per file, where the claim rewords the evidence sentence freely and only the value differs; these are kept apart, read once with the test half, reported per kind as exploratory, and are expected to hold by the 60% rule. Near-copies are clustered across agents before the split: each claim is reduced to its lowercased content stems with typed values masked, and two items whose reduced claims have Jaccard similarity ≥ 0.6, or that share agent and `group`, join one cluster (union-find). The union is split 30% dev / 70% test by a seeded hash of the cluster's smallest item id, so a template never crosses halves, whichever agent wrote it or whatever it was named; a kind with fewer than 20 test items of either expectation is reported as underpowered. The prereg records each file's SHA-256, the split rule and the seed. The agents are the same model family as the implementer; the devlog says so.

**Acceptance.** Guard code is written against the dev half only. When the code is frozen in a commit, `lumen-lab guards-check` reads the test half once and reports, per kind, the fire and hold rates with two-sided 95% Clopper-Pearson intervals. A kind passes when the lower bound of its fire rate and the lower bound of its hold rate are both ≥ 80%, judged separately, so a guard that never fires fails on fire. With about 42 test items per expectation this allows three misses: a kind whose true rates are 95% passes about 83% of the time, and one whose true rate is 85% about 11% of the time; the prereg states these. A kind that fails ships off. A miss is reported as a miss; the test half is not read again to tune, and any later read is labelled exploratory.

**Dev-half refinements.** These were made while writing the code against the dev half only (144 items; final dev count 74 fire, 0 false fire, 2 missed, 68 hold). The test half was not read.

- A hyphenated compound number word is a number (`fifty-eight` is 58).
- A plain integer after a mid-sentence capitalised name is a version (`PostgreSQL 14`, `Java 11`), also when the name is a camel-case token the identifier scan took first (`WordPress 6.2`). `revision` and `draft` join the version keywords.
- Hedge words also apply to claim dates (`around 1950`).
- `1970s` is not a number. Glued suffixes are read for ordinals and table units (`512MB`, `10ms`, `3x`). A token that is a table unit (`GiB`, `MiB`) is never an identifier.
- A tool word followed by a lowercase word is one command identifier (`cargo build`, `git rebase`; `go` and `make` are excluded). Dotted lowercase module paths (`os.path`, each part at least two characters) and flags (`-v`, `--jobs`) are identifiers. Identifier comparison treats `::`, `.`, `\` and `/` as one separator.
- A sentence-initial run of two or more capitalised words that are not stop words is an entity (`Alexander Fleming discovered`); lowercase name particles (`van`, `von`, `de`, `der`, `da`, `di`, `le`, `la`, `du`) may sit inside a run, and a leading `The` is not part of one. The check that a sentence-initial word appears capitalised mid-sentence in the other text runs both ways.
- The slot rule chooses rivals only. A claim value is matched by an equal evidence value in any slot, so `read_manifest` named in a different clause of the evidence still holds.
- `kilometers` and `horsepower` were not added to the unit table; they work through the head rule.

Known dev-half misses, left as they are: `kernel 5.15` (a version after a lowercase word) and `revision B` (a letter revision).

**Expectation.** The entity kind is registered as likely to ship off: names in prose vary more than any other kind, and the slot rule is its only defence.

### 4.3 Pluggable backends

**Backend directory.** A backend is a directory with `model.onnx`, `tokenizer.json` and `backend.json`:

```json
{
  "name": "minicheck-deberta-v3-large",
  "input": "pair" | "template",
  "template": "... {premise} ... {claim} ...",
  "output": "sequence" | "first_token",
  "supported_index": 1,
  "max_tokens": 512,
  "thresholds": {"supported": 0.5, "partial": 0.2},
  "margin": 0.05,
  "licence": "MIT",
  "source": "https://huggingface.co/lytang/MiniCheck-DeBERTa-v3-Large",
  "revision": "<upstream commit>",
  "upstream_sha256": {"model.safetensors": "...", "README.md": "..."},
  "onnx_sha256": "...",
  "export": {"tool": "lumen-lab backend-export", "torch": "...", "transformers": "...", "quantized": "none" | "int8-dynamic"},
  "training_data": {"card_excerpt": "<training-data paragraph, verbatim>", "card_sha256": "...", "includes_ragtruth": false, "benchmark_tuned": false, "disclosed": true}
}
```

`input: pair` feeds (premise, claim) as a tokenizer sentence pair, as `OnnxNli` does today. `template` fills `{premise}` and `{claim}` into the template and feeds one string. `output: sequence` reads `[batch, labels]`; `first_token` reads `[batch, seq, labels]` at position 0 (HHEM). The score is the softmax at `supported_index`.

**Truncation.** Registry ids keep the tokenizer's longest-first truncation, so they behave byte for byte as before. A backend directory cuts only the premise. For `pair`, the encoder truncates the first sequence only. For `template`, the claim and the template text are tokenised first, and the premise is cut to the remaining budget at a token boundary before it is filled in. When the claim and template alone leave fewer than 32 tokens for the premise, the input falls back to longest-first truncation, as registry ids do. Tests feed a premise over 512 tokens and assert the claim's tokens are all present, and a claim over 512 tokens and assert a score is returned.

**Thresholds and margin.** Today both take only a name. They change to `thresholds(id, record: Option<&BackendRecord>)` and `margin::for_backend(id, record: Option<&BackendRecord>)`, where `BackendRecord` is the parsed `backend.json` that `load_backend` returns beside the verifier; they read the record's values when it has them and keep today's values for `lexical` and registry ids. `backend-export` writes 0.5, 0.2 and the NLI margin as placeholders; a backend adopted as the default gets its margin from `margin.py` and its thresholds unchanged (AUROC and AURC do not depend on them; verdict-level numbers in the bake-off are reported only for registry backends).

**Rust.** `onnx.rs` gains `OnnxBackend`, generalising `OnnxNli` to these input and output forms; `OnnxNli` becomes `OnnxBackend` with `input: pair`, `output: sequence` and the index from `config.json`, so existing ids behave byte for byte as before. `registry.rs` gains `load_backend(name, root)`: a registry id loads as today; `onnx:<dir>` or a name found under `<models>/backends/<name>/` loads that directory. `--backend` is an alias of `--verifier` on `verify`, `serve` and `lab verify-bench`; `VerifierInfo.backend` reports the name and `backend_sha256` the ONNX hash.

**Language.** The language gate does not change. The multilingual candidate is scored on English RAGTruth only; lifting the gate needs a non-English labelled set, which is an owner item.

**Python export.** `lumen-lab backend-export <name> --out <models>/backends/<name>` behind a new optional extra `backends` (`torch` CPU, `transformers`, `onnx`). It downloads only the named files and the model card from the official Hugging Face repo at the pinned revision, checks each file's SHA-256 against the value in the prereg, never sets `trust_remote_code`, loads `safetensors` or `.bin` with `weights_only=True`, exports the classifier to ONNX opset 17, and writes `backend.json` with the card's training-data paragraph copied verbatim. Before exporting, it checks that free physical memory is at least 2.5× the fp32 weight file; otherwise it stops with that error and the backend goes on the owner list. The smallest large model (`minicheck-roberta-large`, 1.4 GB) is exported first and its peak working set is recorded; if that peak exceeds 2.5× its weights, the factor is raised to the measured ratio for the rest and the devlog says so. The two 435 M models need about 4.3 GB free and are expected to land on the owner list on this laptop; the prereg says so before any export. A backend above 300 M parameters is written in fp32 and, separately, int8 dynamic-quantised; the bake-off runs the fp32 file when its peak working set fits under 3.5 GB, else the int8 file, and reports which. Parity: on 200 pairs (the 100 owner-adjudicated claims with their evidence and 100 dev items of the extended swap set; none from RAGTruth), the fp32 ONNX scores' Spearman correlation with PyTorch must be ≥ 0.99, and the mean and maximum absolute differences are reported. The int8 file is used only if the fp32 file passed parity and int8 reaches Spearman ≥ 0.98. For one large backend that fits in both forms, the bake-off also reports the fp32-versus-int8 AUROC difference on the first 50 sample answers. The extra is offline tooling: the runtime and the quality gate never need it.

**Candidates.** Upstream revisions are pinned in the prereg. The training-data column below is a plan; the record that counts is the card paragraph `backend-export` copies at the pinned revision.

| Name | Source | Licence | Size | Input | Training data, as the plan expects | Plan |
| --- | --- | --- | --- | --- | --- | --- |
| `nli-deberta-v3-xsmall` | Xenova export of `cross-encoder/nli-deberta-v3-xsmall` | Apache-2.0 | 22 M | pair | SNLI, MNLI; clean | baseline, registry |
| `nli-deberta-v3-small` | Xenova export | Apache-2.0 | 44 M | pair | SNLI, MNLI; clean | registry |
| `mdeberta-v3-base-xnli` | `MoritzLaurer/mDeBERTa-v3-base-xnli-multilingual-nli-2mil7`, its own `onnx/` folder if present | MIT | 280 M | pair | multilingual NLI; clean | registry entry if the author ships ONNX, else export |
| `minicheck-roberta-large` | `lytang/MiniCheck-RoBERTa-Large` | MIT | 355 M | pair | from the card | export |
| `minicheck-deberta-v3-large` | `lytang/MiniCheck-DeBERTa-v3-Large` | MIT | 435 M | pair | from the card | export |
| `hhem-2.1-open` | `vectara/hallucination_evaluation_model`, tokenizer `google/flan-t5-base` | Apache-2.0 | 110 M encoder | template, first_token | not disclosed; treated as contaminated | export, reported only |
| `factcg-deberta-v3-large` | `yaxili96/FactCG-DeBERTa-v3-Large` | MIT | 435 M | template | from the card; treated as contaminated unless it excludes RAGTruth | export |
| `minicheck-flan-t5-large` | `lytang/MiniCheck-Flan-T5-Large` | MIT | 780 M seq2seq | – | – | skipped: generative decoder, 3.1 GB of weights |

A card that names LLM-AggreFact (which contains RAGTruth) as a training, tuning or model-selection set sets `benchmark_tuned: true`, and the backend is treated as contaminated. The three flags and each card's SHA-256 are frozen in a prereg addendum committed after the exports and before any bake-off score; no flag changes after a score exists. HHEM's custom class wraps `T5ForTokenClassification`; the export builds that class from the `flan-t5-base` config and loads the checkpoint's keys into it, so no remote code runs. None of these repos is gated. A backend whose export or load fails within the RAM limit goes on the owner list with its error, and the bake-off reports it as not run.

### 4.4 Bake-off v2

**Order.** The typed guards are frozen and `guards-check` has run before the fit sample is read. The bake-off is run once; a fix made after it is reported as exploratory.

**Power.** With about 200 answers and 1,200 sentences, the half-width of a paired AUROC difference is expected near 0.03 before clustering. The runner computes the minimum detectable gain from the sample's actual group count, by the cluster bootstrap of the paired difference of xsmall against itself with independent score noise matched to M32's spread, after drawing the sample and before scoring any other backend; the devlog states it. A no-change outcome (xsmall stays the default) is the expected result unless a backend gains by more than that.

**Sample.** The fit split is read once more through `reference.export` with purpose "bake-off v2: backend ranking, guards and combiner" and milestone M34; the read is logged. From its records the runner orders the fit groups by SHA-256 of `"M34" + group key` and takes whole groups in that order while the total stays at or below 200 answers, then stops. Every answer keeps all its sentences. The sample's answer ids, the group count and their SHA-256 go in `benchmarks/bakeoff-v2/sample.json`.

**Path.** Each backend runs `lumen verify --batch` on the sample's requests with `--backend <name>`, the shipped premise selection and default preset, and the reports are joined to RAGTruth sentence labels by `reference.answers`. The same premises go to every backend, so a difference in score is the backend's, not the evidence selection's. The lexical score `l` comes from one extra run with `--backend lexical`.

**Budget.** The first 20 answers set a projected wall time. A backend projected over 8 hours runs on the largest prefix of whole 50-answer blocks that fits. It is reported on that prefix, with xsmall on the same prefix beside it, and is not eligible for the default (§4.7).

**Metrics.** Positive class: a sentence RAGTruth marks unsupported. Score: one minus the sentence score, at full `f32` precision.

- Sentence AUROC with ties counted half, point and 95% cluster-bootstrap interval over groups (`reference.estimate`, 2,000 resamples, seed 7).
- AURC: sentences sorted by score from most to least supported, tied scores grouped and their risk averaged; risk at each prefix is the share of unsupported sentences; AURC is the mean risk over all prefixes. Point and interval as above. Lower is better.
- Guarded AUROC: the same with sentences the typed guards fire on scored 0.
- Paired differences against `nli-deberta-v3-xsmall` for AUROC and AURC, bootstrapped on the same resampled groups.
- Typed-guard false fires: the share of human-supported sentences on which a typed guard fires, with a Wilson 95% interval, and every fired sentence written to `benchmarks/bakeoff-v2/fired.jsonl` with its label and kind. Registered action if the point exceeds 2%: guard kinds are disabled one at a time, the kind with the most false fires first, until the point is ≤ 2%; disabled kinds ship off and are listed in the devlog. No rule is changed in response to `fired.jsonl`; T1 is reported for the kinds that remain.
- Per-request p50 and p95 milliseconds and sentences per second from the batch summary; peak working set of the `lumen` process read by the runner (`GetProcessMemoryInfo` through `ctypes` on Windows, `ru_maxrss` elsewhere); model files on disk; fp32 or int8.
- Sentences a backend returns no score for (a NaN or a failed request) are counted, scored 0, and kept in every metric.

**Human sanity check.** Every backend is also scored with `lab verify-bench` on `claims-human-adjudicated.jsonl` (100 claims, 35 supported): AUROC of supported versus not supported, with a Wilson-style bootstrap interval. These claims already chose the uncertainty margin and earlier verifiers, so the check is exploratory and ranks nothing.

**Label types.** Fit-sample numbers: "human-labelled (RAGTruth annotators), fit split, registered sample". Human-claim numbers: "human-labelled (owner, adjudicated), exploratory". Latency and RAM: "measured".

### 4.5 Extended swap set and T1

**Build.** `lumen-lab swapset --seed 20261123` (`python/lumen_lab/swapset.py`) reads the committed corpora `rust-book`, `rust-reference`, `rmcp`, `cuad-test`, `squad-dev` and `qasper-dev` from `data/corpora/` (`.md` and `.txt` files, sorted), keeps prose blocks (no code fences, headings, tables or indented code), splits them into sentences, and keeps sentences of 8 to 60 words. It finds values with its own small regular expressions (plain numbers, numbers with a unit from a short table, four-digit years, written and ISO dates, dotted versions, backticked identifiers, mid-sentence capitalised names). It shares no code with `typed.rs`, and its file hash is committed before `typed.rs` exists. For each kept sentence the premise is the sentence with up to 300 characters of context on each side. Each sentence is used at most once.

- **Swaps (label `unsupported`), six constructions**: a plain number changed to another number with the same following unit, taken from the premise context outside the sentence when one exists, else from the same document (`number-near`) or to ×10 or ÷10 (`number-scale`); a unit changed within its dimension (`unit`); a year shifted by one to five or a written month changed (`date`); a version's last component changed by one (`version`); a backticked identifier or capitalised name replaced by another, from the premise context outside the sentence when one exists, else from the same document (`name-near`). For the other constructions, a swap whose new value already appears in the premise is discarded. Each item records `rival_in_premise`. In-context swaps are the ones `unmatched` cannot catch, but when the evidence spans hold the copied value, the typed rule counts it as matched and does not fire either. They are reported as their own row, outside the pooled rates, and are registered as expected to be missed by every system: the row measures that limit.
- **Supported controls (label `supported`)**: exact copy (`exact`); number reformatted with or without thousands separators or a small number as a word (`format-number`); date reformatted between ISO and written forms (`format-date`); version trailing `.0` added or removed (`format-version`); leading clause trimmed at a comma when at least 8 words remain (`trim`).

Quotas: 80 per swap construction and 60 per control construction, drawn round-robin over corpora from a seeded shuffle; a construction the corpora cannot fill is reported with its actual count. Each item has the `claims-swaps.jsonl` schema plus `label`, `construction`, `corpus`, `source` and `split`. The split is 30% dev / 70% test by seeded hash of the source document, so no document crosses halves. The generator's hash, seed and the output's SHA-256 go in the prereg; the output is committed at `benchmarks/labels/claims-swaps-v2.jsonl` before any typed-guard code. Label type: constructed.

The swaps are near-copies with one value changed, which `swapped` can already catch when the copy is contiguous, and an absent value already turns `supported` into `partial` through `unmatched`. That is why a catch requires `contradicted` or `unsupported` (below), and why system (a) is measured and reported per construction beside (b): T1's number says how many swaps the shipped path catches, and the (a)-to-(b) difference says what the typed guards add.

**Systems.** (a) `<id> legacy` rows: the Phase 4 default path; (b) `<id>` rows: the default path with the typed guards; (c) (b) plus the residual stage (§4.6). All three use `nli-deberta-v3-xsmall`.

**Measures on the test half.** Catch rate = share of swaps whose verdict is `contradicted` or `unsupported` (`partial` and `uncertain` are not catches). False-reject rate = share of controls whose verdict is anything but `supported`. Both are the strict side for the claim being made. Reported per construction first, each with a 95% interval from a bootstrap over source documents (2,000 resamples, seed 7). The pooled catch rate is the unweighted mean of the six swap constructions' rates over items with `rival_in_premise` false; the pooled false-reject rate is the unweighted mean of the five control constructions' rates; both with the same document bootstrap.

**No-rise rule.** One rule is used wherever a false-reject rise is judged (T1 and §4.6): the paired difference of pooled false-reject rates is at most 1 percentage point at the point and at most 2 points at the upper bound of its paired document-bootstrap interval. Guards can only add rejects, so a tolerance is needed; it is registered before any measurement.

**T1 decision.** T1 is met by system S when S's pooled catch rate is ≥ 90% (point), S catches more swaps than (a) by the document-level sign test of §4.6 at p < 0.05, and S against (a) meets the no-rise rule. The shipped system is (c) if the residual is kept by §4.6, else (b). T1 is reported as met or missed for the shipped system; a miss is reported as a miss.

### 4.6 Information residual and substitution flag

**Lab stage first.** `lumen_lab/residual.py`, using the existing `channels` extra (`onnxruntime`, `tokenizers`) and the downloaded `bge-small-en-v1.5` ONNX files.

- Evidence: the single best span the check holds (`evidence.first()`), the one the backend score came from; never the union.
- Token states: the last hidden state of bge-small for the claim and for that span, without the `[CLS]` and `[SEP]` rows, L2-normalised.
- Mass: uniform over content wordpieces (a wordpiece whose word is not in the stop list `claims.rs` uses and has a word character); `w` sums to 1 over the claim, `v` over the evidence. This departs from frontier §4.4, which weights by BM25 IDF: the standalone verifier has no corpus statistics.
- Cost `C = 1 − cos`. Unbalanced Sinkhorn with KL relaxation on both marginals, ε = 0.05, τ = 1.0, 200 iterations or a change below 1e-6, in log space.
- `R = Σ_j w_j · max(0, 1 − (T𝟙)_j / w_j)`.
- Substitution flag: for each claim wordpiece that differs from every premise wordpiece, take the premise wordpiece holding the most transport mass from it; the flag is raised when that premise wordpiece is also absent from the claim, both are in words made of digits or both are in capitalised words, and the cosine of the two states is ≥ 0.5 (a close, but different, token in the same slot).

**Two systems, judged separately.** (c1) = (b) plus the flag: a `supported` or `partial` sentence becomes `contradicted` when the flag is raised. (c2) = (b) plus R: the same when R > r*. r* is fixed on a dev control pool before the test half is read: `swapset --pool` builds one control item for every dev-document sentence not in the set, trying the format and trim constructions in seeded order and an exact copy last, not limited by quota (about ten thousand items). Because the pooled false-reject rate is an unweighted mean over constructions, r* is the smallest R at which the unweighted mean, over control constructions with at least 50 pool items, of the pool share with R > r* is ≤ 0.5%; a construction under 50 items is listed with its own share. The pool is deterministic from the generator hash and the corpora, so it is written to the ignored `python/runs/swaps/` and only its hash is committed. The pool's size per construction, its hash and a bootstrap interval for r* are reported. The expected cost is about half a point, inside the no-rise rule.

**Kill rule (registered).** For each of (c1) and (c2), on the test half: it is kept only if the exact one-sided document-level sign test gives p < 0.05: each source document counts once, as a win when more of its swaps are caught by the component and not by (b) than the reverse, a loss in the opposite case, and is dropped on a tie (`stats.sign_test` on those counts), and against (b) it meets the no-rise rule of §4.5. Counting documents rather than swaps lowers power further: the test needs at least five discordant documents all in its favour, and a gain below about 3 points is not detectable; the devlog says so. A component that fails is dropped. If both fail, `residual.py` and its tests are deleted, the result stays in the devlog and ledger, and frontier §4.4 is marked as tested and dropped. If one is kept, it is ported to Rust (`residual.rs`, a token-state method on `OnnxEmbedder`) with a parity test on the test half: R within 1e-4 and identical flags. (c) in §4.5 is (b) plus the kept components.

### 4.7 Default-backend rule (registered)

1. **Eligible by source**: `nli-deberta-v3-small`, the one backend besides the incumbent that `lumen pull` can fetch without a local export. `nli-deberta-v3-xsmall` is the incumbent. `mdeberta-v3-base-xnli` is reported only: at 280 M parameters it is expected to fail the 4× latency limit, and the language gate keeps its multilingual use off. So k is expected to be 1, and the rule is a single paired test of `small` against `xsmall`.
2. **Eligible by result**: the backend's training data is disclosed and excludes RAGTruth and LLM-AggreFact; it ran the whole sample; its peak working set is ≤ 2.0 GB (a third of the laptop's 5.8 GB, leaving room for the server, the store and the embedder); its per-request p50 is ≤ 4× `nli-deberta-v3-xsmall`'s on the same sample.
3. **Pick**: among backends eligible by both, the highest fit-sample sentence AUROC point.
4. **Replace**: with k the number of backends eligible by both source and result, the pick becomes the default only if the lower bound of its paired AUROC gain over `nli-deberta-v3-xsmall`, at the two-sided level 1 − 0.05/k (Bonferroni), is above 0, and its AURC point is not higher. Otherwise `nli-deberta-v3-xsmall` stays.
5. **Exported backends**: an exported clean backend that meets step 2 and would pass step 4 against `nli-deberta-v3-xsmall` on its own, with k counting it, is recorded as "wins pending publication". The default does not change; publishing exported weights is an owner decision and goes on the owner list.
6. A new default gets its uncertainty margin from `margin.py` on the owner's dev claims, as `nli-deberta-v3-xsmall` did; those claims were used before, and the devlog says so.

### 4.8 Monotone combiner

`lumen_lab/combiner.py`, numpy only. Features per sentence: backend score `s`, lexical score `l`, and R if kept. Model: `p = σ(b + a_s·s + a_l·l − a_r·R)` with every `a ≥ 0`, so support never falls when `s` or `l` rises or when `R` falls. The guard is a fixed override, as in the runtime, not a fitted weight: a sentence a typed guard fires on gets `p = 0` and is left out of the fit, because a weight estimated from a few dozen fires says more about the sample than the signal. The number of fired sentences per fold is reported. Fitted by projected gradient descent on mean log loss plus L2 0.01 on the `a` weights: zero start, step 0.5, 2,000 iterations or a loss change below 1e-9. Evaluated by 5-fold cross-validation split by RAGTruth group (folds by the group order of §4.4): out-of-fold sentence AUROC and AURC with cluster-bootstrap intervals, against the backend score alone on the same folds. Fitted on xsmall's fit-sample scores, and on the new default's if one is adopted. The final weights, fitted on the whole sample, go to `benchmarks/bakeoff-v2/combiner.json`. The combiner is exploratory, because the same sample chose the backend, and does not enter the runtime in this phase: its output is not a calibrated probability, and calibration on the calibration split is Phase 6's work.

### 4.9 Pre-registration

`docs/prereg/2026-11-23-better-signals.md`, committed before any guard code, any residual code and any bake-off score. It holds:

- the three guard definitions (§4.2), the check-set procedure, the clustering and split rule and seed, the file hashes, the per-kind 80% lower-bound targets with their pass probabilities, the entity expectation and the one-read rule;
- the export memory factor and the expectation that the 435 M models land on the owner list (§4.3);
- the swap-set generator's file hash, seed, quotas and output hash, the dev/test split, the measures and the T1 decision rule (§4.5);
- the residual's parameters, the flag rule, the r* rule and the kill rule (§4.6);
- the bake-off order, sample rule, budget rule, metrics, the 2% false-fire bound and the default rule with its named backends (§4.4, §4.7);
- the upstream revisions and file hashes of every candidate;
- the combiner's features, constraints, optimiser settings and evaluation (§4.8).

Any later analysis not listed there is labelled exploratory.

## 5. Files

| File | Change |
| --- | --- |
| `crates/lumen-verify/src/typed.rs` | new: extractors, alignment, guards, glossary |
| `crates/lumen-verify/src/claims.rs` | `Contradiction` gains four kinds; `thresholds` reads the backend record |
| `crates/lumen-verify/src/check.rs` | step 4 after `guard`; reasons for the new kinds; `Checker` carries the glossary and the library-only `typed` field |
| `crates/lumen-verify/src/margin.rs` | `for_backend(id, record)` reads the backend record |
| `crates/lumen-verify/src/format.rs` | four `Reason` variants |
| `crates/lumen-models/src/onnx.rs` | `OnnxBackend` with input and output forms and premise-only truncation |
| `crates/lumen-models/src/registry.rs` | `mdeberta-v3-base-xnli` spec if ONNX is published; `load_backend` for local directories |
| `crates/lumen-cli/src/main.rs`, `verify.rs`, `bench.rs` | `--backend`, `--glossary`; `legacy` rows in `verify-bench` |
| `crates/lumen-server` | `serve --backend`, `--glossary` |
| `python/lumen_lab/backends.py` | `backend-export` |
| `python/lumen_lab/swapset.py` | extended swap-set generator and the `--pool` dev control pool |
| `python/lumen_lab/guardsets.py` | check-set validation, split and `guards-check` |
| `python/lumen_lab/bakeoff.py` | sample, runs, metrics, RAM, T1, report |
| `python/lumen_lab/residual.py` | lab residual and flag (deleted if dropped) |
| `python/lumen_lab/combiner.py` | monotone combiner |
| `python/lumen_lab/stats.py` | two-sided `clopper_pearson` |
| `python/pyproject.toml` | extra `backends` |
| `benchmarks/labels/guards/*.jsonl`, `claims-swaps-v2.jsonl` | registered sets |
| `benchmarks/bakeoff-v2/` | sample, per-backend summaries, fired sentences, combiner, T1 results |
| `docs/prereg/2026-11-23-better-signals.md` | pre-registration |
| `docs/verify-format.md`, README, book, CHANGELOG, `docs/claims-ledger.md`, `docs/devlog/M34.md` | docs |

`language.rs` does not change (§4.3, "Language").

## 6. Edge cases

- A claim with two values of one kind, one matched and one with a rival: the guard fires for the unmatched one.
- A value matched in one span and with a rival in another (`1.75` in a release note, `1.70` in a changelog window): matched, so nothing fires.
- "Tokio runs on Linux" against "Tokio runs on Rust threads": `Linux` and `Rust` share the slot `run`, each side has one unmatched entity, so it fires; that is a wrong fire if Linux is true elsewhere. Against "Tokio, a Rust runtime, runs on threads" there is no same-slot rival. The 2% bound measures how often the first case occurs in real answers.
- "Version 2" in the claim and "2.0" in the evidence: version normal forms are equal.
- "Rust 2021 edition": a version, not a date.
- "spawns 4 worker threads" against "spawns 8 worker threads and 4 I/O handles": the claim's 4 has head `worker`, matched by nothing with head `worker` equal to 4, rival 8 has head `worker`, so it fires; this is a true mismatch. Against "8 threads per core and 4 worker threads", 4 is matched and nothing fires.
- `1,000` versus `1.000` (European thousands): the decimal reading is used; the guard can fire falsely. The README says the extractors are English-format.
- A number inside an identifier (`E0425`, `u32`): identifiers are extracted first.
- Evidence with many values of the claim's kind (a table): the 60% context overlap must hold in the rival's own span.
- A backend returning NaN or a wrong output shape: load fails with the shape in the error; NaN scores are treated as 0.
- `--backend` naming both a registry id and a local directory: the registry id wins; the local directory needs `onnx:<dir>`.

## 7. Compatibility

- `lumen-verify/0.1` stays. Four reasons are added; the format doc lists them. Readers that reject unknown reasons must update; the format doc already says reasons may grow.
- Default-preset verdicts change only for sentences a typed guard fires on. The CHANGELOG says so, and the M34 devlog counts them on the fit sample and on the eval-gate fixtures.
- `--verifier` keeps working. Registry ids load byte-identically and keep their thresholds and margin.
- The `exact` preset does not run guards, backends or the residual.

## 8. Testing strategy

**Rust, failing on the old code by assertion:**

- `typed.rs` unit tests: one firing and one holding case per reason; range, head, bare-year and edition cases; `1 year` against `12 months` holds; `Python 3.12` against `Rust 1.75` holds (different slot); the `worker threads` pair from §6; identifier-number spans; the glossary.
- `check.rs`: a request whose claim drops a leading clause and swaps `512 KB` for `512 MB` is `contradicted` with `unit_mismatch`; a `partial` sentence with a rival becomes `contradicted`; a value matched in a second span does not fire; a `Quoted` sentence with a rival elsewhere stays `supported`; eval-gate fixture verdicts under steps 1–3 are unchanged; the same claim with `2020-01-05` against "5 January 2020" is `supported`; the `Recorder` pair set for a request is the same with and without the typed step.
- `onnx.rs`: `OnnxBackend` builds the `pair` and `template` inputs from a `backend.json` fixture with the tokenizer only; a premise over 512 tokens keeps every claim token; a `first_token` output shape is read at position 0.
- `registry.rs`: `load_backend` resolves a local directory and rejects one without `backend.json`; `margin.rs` and `thresholds` read a backend record and keep registry values.

**Python:** `swapset` determinism (same seed, same hash), quotas, document-disjoint split, no swap value already in the premise; `guardsets` schema, near-copy clustering across agents (two renamed templates land in one cluster), split and per-kind lower-bound report; `bakeoff` sample rule, tied AUROC and AURC on hand-worked examples, paired bootstrap, document bootstrap and document-level sign test for T1; `stats.clopper_pearson` against known values; `residual` Sinkhorn marginals on a toy case and the flag on a constructed pair; `combiner` monotonicity (non-negative weights) and group-disjoint folds; `backends` refuses a hash mismatch, never passes `trust_remote_code`, and truncates the premise only.

**Checks:** `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check`, `uv run pytest`, `uv run ruff check .`, `uv run mypy lumen_lab`, and the quality gate as `.github/workflows/eval-gate.yml` runs it.

## 9. Risks

| Risk | Effect | Answer |
| --- | --- | --- |
| Large exports exceed 5.8 GB RAM | A backend cannot be built | Export one at a time with nothing else running; a failure goes on the owner list with its error |
| Large backends are slow | The bake-off takes days | The 8-hour budget prefix; a prefix backend is reported but not eligible |
| int8 costs accuracy | A large backend looks worse than it is | fp32 when it fits; the quantisation column; one fp32-versus-int8 measurement |
| Guards fire on format variants not foreseen | False rejects rise | Holding cases per kind, supported controls in T1, the 2% false-fire bound on human-supported sentences |
| The swap generator and the guards share an author | T1 is optimistic | Separate extractors, generator committed first, document-disjoint test half read once, (a) reported beside (b); the devlog states the shared authorship |
| The check-set agents share the implementer's model family | Blind spots are shared | Stated in the devlog; the human-supported false-fire bound is the independent check |
| HHEM or FactCG disclose RAGTruth later | Ranking changes | They are already treated as contaminated unless their card says otherwise |
| 200 answers give wide intervals | The default rule rarely replaces xsmall | That is the rule working: no replacement without evidence |

## 10. Alternatives considered

- **Long-chunk evidence for long-context backends** (top-k 400-token chunks by bge-small). Not built: it would confound backend and evidence selection in the bake-off, and the shipped windows already reach 600 characters. Kept as a later experiment.
- **Paraphrased swaps in the T1 set.** Not built: writing a paraphrase without an LLM gives either a near-copy or noise, and no LLM runs here. A human- or LLM-written paraphrase swap set is an owner item.
- **A runtime switch for the typed guards.** Not built: `verify-bench` writes the `legacy` row through a library-only `Checker` field, so the CLI, server and request format gain no flag that only measurement needs.
- **Residual straight in Rust.** Not built first: if the kill rule drops it, the Rust code would be written and deleted.
- **Combiner in the runtime now.** Not done: an uncalibrated combined score would change thresholds without a calibration set. Phase 6 owns calibration.
- **MiniCheck-Flan-T5-Large.** Skipped for size and its decoder.
- **Hosting exported ONNX files.** An owner decision (licences allow it, but it is a publication).

## 11. Acceptance criteria

1. The prereg is committed before guard code, residual code and bake-off scores, with every hash it promises.
2. The check-set test half is read once, and each kind's fire and hold lower bounds are reported. A kind ships on only if it passes there and survives criterion 3.
3. Typed guards fire on at most 2% (point) of the fit sample's human-supported sentences under xsmall, after the registered disabling action if needed; every fired sentence is listed.
3a. **Guards outcome.** At least two of the six kinds ship on, at least one of them number or unit. If fewer survive criteria 2 and 3, the typed guards are reported as failed in the devlog, the ledger and the CHANGELOG, not as shipped, and no T1 claim is made for them.
4. The quality gate passes without re-baselining, and the number of eval-gate fixture verdicts the typed guards change is listed in the devlog.
5. `--backend` loading is proven by a tokenizer-only fixture test; every candidate is either scored or on the owner list with its error.
6. Bake-off v2 results for every backend that ran are in `benchmarks/bakeoff-v2/` and the ledger, with contaminated backends unranked on the fit sample.
7. The default rule is applied as registered, with its minimum detectable gain stated beforehand, and its outcome recorded, including "no change".
8. T1 is measured and reported met or missed, per construction and pooled, with the in-context row apart. A miss means the README, book and CHANGELOG describe typed-swap catching by the measured rates only, never as "catches typed swaps"; each residual component is kept or dropped by the kill rule, and a dropped one leaves no runtime code.
9. The combiner's cross-validated AUROC and AURC are reported against the backend alone, as exploratory.
10. All checks pass; docs, ledger and devlog M34 are written.
