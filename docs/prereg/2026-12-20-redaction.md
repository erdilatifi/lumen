# Redaction benchmark

Fixed on 2026-12-21, before any redaction engine exists. It covers one scored run, the one that judges the Stage 3 engine. The test data does not exist yet: its seed is the SHA-256 of this file with LF line endings. Editing this file changes the seed. Later changes are dated addenda in separate files.

## Data

| Part | Source | Test set |
| --- | --- | --- |
| G | `pii/generator.py`, split `test` | 1,400 documents, seed from this file |
| T | TAB, MIT, commit `558e09e26d6b36f5f78440074e6a233946d98bd9` | `echr_test.json`, all of it |
| N | `gretelai/synthetic_pii_finance_multilingual`, Apache-2.0, revision `7b844d16738527a04264f50214cb426a4cea0897` | its test split; reported, not part of any rule |

Validation is G split `validation` (seed 20261221, 1,400 documents), TAB dev (127 documents) and 127 TAB train documents drawn with seed 20261221. No test split of TAB or N is read before the scored run.

The three splits of G use separate templates, and a surname, street, domain, product name, code identifier or title belongs to one split by a hash of its value. One document in ten is in a non-English language (German, French, Spanish, Italian, Albanian). Those documents are a separate stratum, reported and not gated. Nemotron-PII is not used, because a candidate model was trained on it.

## Scoring

`pii/score.py` scores character spans and imports nothing from Lumen's redactor.

- An entity is caught when every alphanumeric character of every mention is covered. The predicted type is ignored. On TAB the words `mr`, `mrs`, `ms`, `no`, `nr` and `about` need no cover, with or without a full stop. `evaluation.py` forgives them only without one. Annotators put them inside spans, and they identify nobody. Without this a system that leaves a title visible loses the entity, which on TAB dev takes Presidio with the small model from 0.46 to 0.13 on direct identifiers.
- Precision is the share of redacted alphanumeric characters that lie on an identifier. On TAB a direct or a quasi identifier counts.
- A trap false positive is one merged redacted region touching one trap sentence.
- TAB entities follow `evaluation.py`: one entity per annotator and entity id, direct when the first mention is direct, `NO_MASK` mentions excused. Unlike `evaluation.py`, words are not forgiven by their part of speech (determiners, prepositions, conjunctions). The workflow runs both on TAB dev and fails unless the two give the same entity recall when `evaluation.py` forgives those six words, with or without a full stop, and non-alphanumeric characters only. It prints the recall under `evaluation.py`'s own rules beside it.

## Rivals

Revisions are pinned in `pii/worker.py`, packages with hashes in `benchmarks/pii/requirements/`, licences in `benchmarks/capeval/LICENSES.md`. Lumen at `main` is the redactor in `crates/lumen-server/src/share.rs`, called through `examples/redact_lines.rs` with no user terms; spans are read from its markers. A system that does not run on a free GitHub runner is `not run` with its reason and is not counted as beaten.

Model inputs longer than 120 words are cut into windows with 30 words of overlap. Presidio reads whole documents. Models with a score threshold are run at 0.05, so thresholds below that are not available.

## Operating rule

The same rule for every system, on validation only. Among settings whose character precision is at least 0.80 on both G and TAB, take the one with the highest primary recall. A system with no such setting takes its most precise one and is marked. A setting is:

1. a label set: all labels; without labels that do not name an identifier (organisations, medical conditions, occupations and the like); or also without generic date and time labels (`VARIANTS` in `pii/operate.py`);
2. one threshold from `GRID`;
3. then passes over the labels, at most three, each given the threshold from `GRID`, or removed, when that raises recall without losing the floor.

The passes start twice: from the best setting of steps 1 and 2, and from the best of the settings that give each label the lowest threshold at which that label alone reaches precision 0.80 or 0.90. The better end point is kept.

Stage 3 fits its engine with the same three freedoms or fewer.

The best rival is the one with the highest validation primary recall under this rule. The test run uses the settings stored from validation.

## Primary metric

Caught-entity recall: the mean of two equal halves, G test (English stratum, mean over the 20 types) and TAB test direct identifiers.

## Superiority

The 95% paired bootstrap interval of engine minus best rival has its lower bound above 0, and the point difference is at least 0.03. The resampling unit is the document, G and TAB resampled separately, 10,000 draws, seed 20261221. The difference to every other rival is reported with one-sided p values, Holm-adjusted.

## Floors, all required on the test sets

- Character precision at least 0.80 on each half.
- At most 0.03 below the best rival's precision on each half.
- At most 20 trap false positives per 1,000 trap sentences.
- Recall at least 0.95 for emails, IBANs, cards and pattern secrets in normal form.
- No type more than 0.05 below Lumen at `main`.

## Size and power

At least 4,000 G test entities in the English stratum and all of TAB test. Before the run, a simulation on validation discordance must show at least 80% power for a difference of 0.03.

Power here means the chance that the lower bound is above 0 when the true difference is 0.03. The full rule also asks for a point difference of at least 0.03, and at a true difference of exactly 0.03 the estimate falls below it about half the time, whatever the sample size. Both probabilities are reported for true differences of 0.03, 0.04 and 0.05. When 1.96 standard errors exceed 0.03, a lower bound above 0 implies a point difference above 0.03, and the two probabilities are equal.

The engine does not exist, so the discordance is taken between two rivals. TAB test has 127 documents and cannot be enlarged.

### Result on validation

Measured on validation only, run 50832227319 at commit ff80d68. No test data exists yet. The numbers are in [`benchmarks/results/pii/validation/`](../../benchmarks/results/pii/validation/): `scores.json` for the run, `power-sensitivity.json` for the sizes and pairs below.

The requirement is not met. With the two strongest rivals, 1,260 English G test documents and 127 TAB documents, the standard error of the primary difference is 0.0205.

| True difference | Power |
| --- | --- |
| 0.03 | 33% |
| 0.04 | 52% |
| 0.05 | 70% |

TAB sets the limit, so enlarging G does not repair it. With the same pair the standard error is 0.0045 on the G half alone and 0.0407 on the TAB half alone, and G sizes of 1,260, 5,040 and 20,000 documents give power of 33%, 33% and 33% at 0.03. Pairing the strongest rival with the third or the fourth instead of the second gives 57% or 43% at 1,260 documents. G therefore stays at 1,400 documents.

The primary metric and the thresholds are unchanged. A true difference of about 0.06 is needed for 80% power with the strongest pair. A smaller true difference is likely to be reported as a miss.

### Rivals on validation

The primary column is the mean of G and TAB recall at the operating point of each system. Every system reached the precision floor. The best rival by this measure is `gliner2-fastino`.

| System | Primary | G recall | G precision | TAB direct | TAB precision | Trap false positives per 1,000 |
| --- | --- | --- | --- | --- | --- | --- |
| gliner2-fastino | 0.883 | 0.869 | 0.800 | 0.896 | 0.801 | 539 |
| nvidia-gliner-pii | 0.741 | 0.878 | 0.800 | 0.605 | 0.811 | 595 |
| openmed-pii-small | 0.619 | 0.757 | 0.916 | 0.480 | 0.906 | 390 |
| gliner-pii-edge | 0.604 | 0.747 | 0.801 | 0.462 | 0.801 | 453 |
| openai-privacy-filter | 0.447 | 0.553 | 0.819 | 0.341 | 0.935 | 180 |
| gliner-pii-base | 0.424 | 0.688 | 0.800 | 0.160 | 0.800 | 673 |
| gliner-multi-pii | 0.376 | 0.738 | 0.800 | 0.013 | 0.859 | 241 |
| presidio-lg | 0.356 | 0.264 | 0.908 | 0.448 | 0.814 | 128 |
| presidio-sm | 0.346 | 0.274 | 0.841 | 0.419 | 0.819 | 159 |
| lumen-main | 0.294 | 0.215 | 0.966 | 0.373 | 0.968 | 0 |

## One run

One scored run. A miss is published. A second attempt needs a new test seed, a new preregistration and the first result beside it.

## Code covered

SHA-256 of each file with LF line endings. A test fails when one of them changes.

| File | SHA-256 |
| --- | --- |
| `pii/templates.py` | `017873116365b0bccdd854134231f123e6b6649ae0b15005e26a8219373765bc` |
| `pii/generator.py` | `b95d7a7b9723bfb5caf4dda417f9a8304e08b3ed6a05cffbf0f05105b0d56d22` |
| `pii/corpus.py` | `c244bdac5540f1c6b8654405547b68685a904241b62545328117e0533c41c6fe` |
| `pii/score.py` | `d6f328fa52255bb5f06229a9242d4f624c0c5de6f9d8a3569c2437ba531276f6` |
| `pii/operate.py` | `d01020f91993b8916e320802020157f2a624153ff4473663b36d1f7034383010` |
| `pii/worker.py` | `aef33fe0b52e5dae8706e8c40317b6faf95f0f85ea73586e19b448f7d8c78e91` |
