# Stage 3 design: the redaction engine

Design for Stage 3 of [`2026-12-20-next-level-build.md`](2026-12-20-next-level-build.md). The engine is judged once under [`docs/prereg/2026-12-20-redaction.md`](../prereg/2026-12-20-redaction.md), which this design does not change. A builder can follow this file without choosing a method.

Outcome, 2026-12-22: no tagger passed the checks, so the engine ships rules only. See [addendum 2](2026-12-22-stage-3-design-addendum-2.md). One build, `ettin-68m` with `blocks`, gets a second time measurement under the rule in [addendum 3](2026-12-22-stage-3-design-addendum-3.md); until it has run, addendum 2 stands. The parts below that describe the tagger are the plan as written before the measurement.

Every number has one of these labels:

- **committed**: in `benchmarks/results/pii/validation/`, run 50832227319 at commit ff80d68.
- **prototype**: from a local Python prototype of this engine, on the validation set only (1,654 documents) and with the model spans stored by run 50832227319. It has no run id, so it is an estimate until the build repeats it on CI.
- **computed**: arithmetic, repeated here from the formula.
- **estimate**: a judgement.

## 1. In short

The engine is rules first, a small tagger second.

1. Normalise the text, keeping a map to the original offsets.
2. Find structured identifiers by shape and by cue words.
3. Find names and addresses with cue words, address shapes and a 44M-parameter tagger. No other tagger label is used.
4. Drop tagger spans that are streets, companies or titles of works. Widen the rest to the full name or address.
5. Redact a value found once everywhere in the package.
6. Merge all spans and replace once.

| System, validation | Primary | G recall (precision) | TAB direct (precision) | Trap per 1,000 | Label |
|---|---|---|---|---|---|
| `gliner2-fastino`, the best rival | 0.883 | 0.869 (0.800) | 0.896 (0.801) | 539 | committed |
| Lumen at `main` | 0.294 | 0.215 (0.966) | 0.373 (0.968) | 0 | committed |
| This engine, tagger threshold 0.80 | 0.981 | 0.977 (0.996) | 0.986 (0.899) | 0 | prototype |
| This engine, no tagger | 0.924 | 0.947 (0.996) | 0.900 (0.955) | 0 | prototype |
| Transfer check, tagger threshold 0.80 | 0.932 | 0.878 (0.992) | 0.986 (0.899) | 17 | prototype |

These figures leave out the rules that `share.rs` has today. With them, recall and traps stay the same and G precision is 0.985, or 0.981 in the transfer check (prototype).

The 0.981 is optimistic, because the word lists were written while looking at validation misses. The transfer check removes every cue word, name label and title cue that does not occur in the `fit` templates and scores validation again. The shape rules stay as they are, so it is still slightly optimistic. Expect about 0.93 to 0.97 on the test set (estimate).

The older file `benchmarks/results/capeval/redaction.json` names Presidio as the best rival. It is the earlier capability comparison. The preregistration names `gliner2-fastino`, and that is the rival used here.

## 2. Chance of winning

Engine minus `gliner2-fastino` on validation, paired bootstrap as preregistered (prototype):

| Engine | Difference | 95% interval | Floors failed |
|---|---|---|---|
| Full | +0.098 | 0.081 to 0.117 | none |
| Transfer check | +0.049 | 0.031 to 0.068 | none |

With the test sizes (1,260 English G documents, 127 TAB documents) this pair has a standard error of 0.0133. The two strongest rivals gave 0.0205 (committed).

Power, simulated on validation differences (prototype):

| True difference | Lower bound above 0 | Also at least +0.03 |
|---|---|---|
| 0.03 | 60% | 49% |
| 0.04 | 86% | 77% |
| 0.05 | 97% | 94% |

My estimates for the scored run:

- Superiority over the best rival: about 90%.
- Every floor: about 75%. The trap floor (at most 20 per 1,000) is the main doubt. The transfer check gives 17, and unseen trap wording can be worse.
- All conditions together: about 65 to 70%.

All prototype figures use the 32-bit model. The int8 loss is unmeasured and is included in these estimates only as a guess.

## 3. The owner's solution, Problem 8

Source: cells 40 to 42 of the owner's notebook, recomputed in a separate script. The recomputed values match the notebook.

| Idea | Decision | Reason |
|---|---|---|
| Luhn check on cards: a random 16-digit string passes 10% of the time | Adapt | Computed 0.0996. Used to name the kind (`card`), never to reject. On validation, normal, spaced and Unicode cards all pass, but 1 of 52 misspelt and 0 of 52 partial cards do. Requiring the check would cap card recall at 157 of 260, 0.60 |
| IBAN mod-97: chance 1 in 97 | Adapt | Computed 0.0102 by simulation, 0.0103 exact. Same use. 0 of 51 misspelt and 0 of 52 partial IBANs pass, so a gate would cap recall at 0.60 |
| Split recall into structured and contextual types, and ask what the tagger must add | Adopt | It sets the architecture. In G, 18 of the 20 types are structured. Rules alone average about 0.98 on them, 0.53 on names and 0.78 on addresses (prototype). The tagger is therefore used for names and addresses only |
| Rules-only ceiling: 0.285, 0.475 and 0.665 at structured shares 0.3, 0.5 and 0.7 | Adapt | Computed, same values. The formula gives contextual types zero recall. With cue words and address shapes the rules reach 0.924 without a tagger, so rules-only mode is useful when the model is missing |
| Contextual recall needed for 0.80 overall: 0.736, 0.650, 0.450 | Reject as a target | Computed, same values. The bar here is the rival's 0.883 plus 0.03, not 0.80 |
| Entities needed to show recall above 0.80: 398, 94, 37 at true 0.85, 0.90, 0.95; above 0.90: 203 and 89 at true 0.95 and 0.97 | Adopt for reading per-type results | Same values from an exact one-sided 5% test. A two-sided 95% interval needs 494, 113, 48, 255 and 114. G has about 259 entities per type on validation, so a type at 0.90 can be shown to beat 0.80, and a type at 0.85 cannot |
| Clopper-Pearson width at recall 0.85: 0.765 to 0.914 with 100, 0.804 to 0.888 with 300 | Adopt for the report | Same values. With 259 entities it is 0.800 to 0.891. The result file prints this interval for each type. The primary metric keeps the preregistered bootstrap, because entities in one document are not independent |

These sample sizes cannot rescue the TAB half: TAB test has 127 documents and cannot be enlarged.

## 4. Pipeline

New module `crates/lumen-server/src/redaction/`. Appendix A holds the prototype source with every pattern and word list. Where prose and appendix differ on what is detected, the appendix wins. The patterns need lookaround, so the module uses `fancy-regex` 0.14, already in `Cargo.lock`.

All 51 compiled patterns were run in `fancy-regex` 0.14.0 and in Python on the 1,654 validation documents. The matches are identical, except that Python counts `²` as a word character in one pattern (prototype). Three points follow for the port:

- **Backtracking limit: 10,000,000 steps.** The default of 1,000,000 applies to one search over the rest of the text, and ordinary prose of 100,000 characters exceeds it.
- **One pattern gets a prefix.** The rule for a cut-off email (`…@` with nothing after it) is quadratic on a long unbroken token. It starts with `(?<![^\W_])(?<![^\W_][\w%+.-])` in the build. This skips only starts that an earlier start already covers, so the matches are the same on all validation documents.
- **Value after a cue.** Compile the value pattern as `(?:VALUE)|` and search from the end of the cue. The empty alternative ends the search at that position. Without it, a failed match scans the rest of the text. All 15,324 cue positions on validation give the Python result.

### 4.1 Normalised view (`view.rs`)

`View::new(&str)` holds the normalised text and, for each of its bytes, the byte range of the source character in the original.

- Drop U+200B, U+200C, U+200D, U+2060, U+FEFF, U+00AD.
- Map U+00A0, U+202F, U+2007, U+2009 to a space, U+2010 to U+2013 and U+2212 to `-`, and full-width digits to ASCII digits.
- Change nothing else. There is no Unicode normal form and no case folding, so each view character comes from exactly one original character.

`View::original(start, end)` returns the start of the first source character and the end of the last. Rules and tagger both read the view. The stored predictions used the raw text, so the gain for the tagger on Unicode forms is not measured.

### 4.2 Structured rules (`rules.rs`)

Three groups, all on the view:

1. The rules in `share.rs` today, unchanged. Adding them to the prototype keeps recall and traps the same and moves G precision from 0.996 to 0.985 (prototype).
2. **Shapes** (`STRONG`): secrets, URLs, emails including `[at]` and `[dot]`, IP addresses, IBANs, digit groups of 7 or more, letter-prefixed identifiers, docket numbers, handles, titled names.
3. **Cues** (`CUES`): a cue word, up to eight filler words or signs, then a value of the expected shape. The value is matched directly after the longest gap, without backtracking into the gap.

Guards: a value inside an ISO timestamp is dropped. An `id` or `phone` cue value needs two digits and must not be an ISO date, a version number or a year from 1900 to 2099. A labelled value that fails its checksum is still redacted.

### 4.3 Names and addresses without a model (`names.rs`)

- Name label, then `:`, `=` or `|`, then up to five capitalised words.
- Address label, then `:`, `=` or `|`, or a value that contains a digit.
- Three address shapes: number, words and postcode; street, number, postcode and city; the same without the comma.

### 4.4 Tagger spans (`names.rs`)

Keep spans with a score of at least 0.80 and one of these labels:

- name: `first_name`, `last_name`;
- address anchor: `street_address`, `postcode`, `coordinate`;
- address part: `city`, `state`, `county`, `country`, only when an anchor starts or ends less than 25 characters away.

Then, in this order:

1. Trim non-alphanumeric ends and widen to whole words.
2. Join neighbours at most 3 characters apart, on the same line, with only spaces, commas, full stops, apostrophes or hyphens between them. A join of different kinds becomes an address.
3. Grow left and right over adjacent capitalised words and name particles, stopping at a word in `STOP`. Addresses also grow over numbers and postcodes.
4. **Trap filter**. Drop the span when one of these holds:
   - it has no digit and ends with a street or place word, or one follows it;
   - it is an address with no digit, no postcode after it, at most three words and no address cue in the 40 characters before it;
   - it ends with a company form, one follows it, or `&` joins it to a neighbour;
   - `shares of`, `stock in`, `branch of` or similar comes right before it;
   - a title cue such as `novel`, `copy of` or `film` comes right before it.

The filter applies to tagger spans only. A rule span is never dropped.

### 4.5 Consistency (`spread.rs`)

Take each found value of at least 5 characters. For a name, redact every whole-word repeat of each capitalised part of at least 3 letters that is not in `STOP` or `COMMON`. For any other rule or cue value, redact every whole-word repeat of the full value. Address spans from the tagger are not repeated. The prototype worked within one document; the build collects the values from all texts of the package first. The package is the claim and all its quotes, so a name found in a quote is also removed from the claim. `redact` takes one text, so `assess` calls a new `redact_package(texts, terms, found)` that takes the claim and all quotes. `redact` is the same function with one text.

### 4.6 Merge (`merge.rs`)

`Found { start, end, kind, score, source }` in byte offsets of the original text. Sort by start, take the union of overlapping spans, and give the union the first kind in this order: url, email, path, uuid, secret, iban, card, national_id, ip, phone, number, date, id, handle, name, address, term. `uuid` comes before `secret` because a UUID also matches the rule for long mixed tokens. Spans that only touch stay separate. Then replace once, from the end of the text to the start.

- Existing kinds keep their markers. New markers are `[DATE]`, `[ID]` and `[ADDRESS]`. The appendix names map as follows: `dob` to `date`, `case_id` to `id`, `username` to `handle`. A user term keeps `[REDACTED]` and the count key `term`.
- The counts in `found` are merged regions.
- A span of kind `number` or `id` whose text is 13 to 19 digits, apart from spaces and hyphens, and passes Luhn becomes `card`. One of 15 to 34 letters and digits that starts with two letters and two digits and passes mod-97 becomes `iban`. This happens before the merge and only names the kind.
- If a pattern fails at run time, for example at the backtracking limit, the whole text becomes `[REDACTED]`. The engine never returns text it could not check.

## 5. The tagger

### 5.1 Choice

The plan's bake-off stays, with two candidates. Both run inside the full engine, at the same threshold.

| Candidate | Revision | Weights licence | Training data | Status |
|---|---|---|---|---|
| `OpenMed/OpenMed-PII-SuperClinical-Small-44M-v1` (DeBERTa-v3-small) | `a2360d3f42526fc660ac3b2b2301e1c2d94eba61` | Apache-2.0 | `nvidia/Nemotron-PII`, CC BY 4.0 | First choice, all prototype figures use it |
| `kalyan-ks/ettin-68m-nemotron-pii` (ModernBERT) | `7d166a6dcb6c2966d45dde4b9ae851f7dc37ecb0` | MIT | same | Not measured yet |

Licences and revisions were read from the Hugging Face API on 2026-12-22. CC BY 4.0 allows commercial use with attribution, so both pass ADR 0019. Attribution goes in `docs/book/src/models.md`. The pretraining corpora of the encoders are not licensed clearly, as ADR 0019 already records for Lumen's other encoders. Nemotron-PII is not part of the benchmark.

Rule, from the plan: highest validation primary recall with precision of at least 0.80 on both halves, among candidates with weights up to 200 MB, peak memory up to 700 MB and p95 up to 400 ms per 1,000 characters on a CI runner. Within 0.01, the smaller file wins. If neither qualifies, stop and report.

`knowledgator/gliner-pii-edge-v1.0` is out. In the prototype it gave 0.983 with TAB precision 0.568 at threshold 0.3, 0.953 with 41 traps at 0.5, and 0.926 at 0.7 (prototype). It never beats OpenMed at an allowed point, and its span decoding would have to be ported.

### 5.2 Export

`python/lumen_lab/pii/export_tagger.py`: ONNX export at opset 17 with dynamic batch and length, then the existing `adapter/quant.py` `quantise()` with its defaults (dynamic int8, per channel, `MatMul` and `Gather`). `Gather` is needed for the size limit: the int8 file in `OpenMed/OpenMed-PII-SuperClinical-Small-44M-v1-onnx-android` is 467 MB, while the one in the third-party repository `YashaBor/OpenMed-PII-SuperClinical-Small-44M-v1-ONNX` is 172 MB (file listings, 2026-12-22). That repository is tagged Apache-2.0, but it is not from the model's author and nothing ties the file to the pinned weights. Do not pin it.

### 5.3 Decoding (`OnnxTagger`)

1. Cut the view into windows of 120 whitespace words with 30 words of overlap. This is what `pii/worker.py` does, so the stored spans are comparable.
2. If a window exceeds 512 tokens, halve it at a word boundary until it fits. Text is never truncated.
3. Softmax per token, then the best label. Skip special tokens.
4. Group neighbouring tokens with the same entity. `B-` starts a new group. Drop `O`. The group score is the mean of its token scores. This is the `simple` aggregation of `transformers`.
5. Start is the start offset of the first token, end is the end offset of the last, both converted to bytes of the input text.
6. Add the window offset. For identical spans with the same label keep the higher score. Overlapping spans are left to the join in 4.4.

Parity: on the validation texts, the Rust spans equal the `transformers` spans from the same int8 file on at least 99% of sentences, with scores within 0.001.

### 5.4 Threshold and freedoms

The preregistration allows three fitted freedoms. This engine fits **none** in the build: the threshold is fixed here at 0.80 and stored with the model pin.

| Threshold | Full engine: primary, traps | Transfer check: primary, traps |
|---|---|---|
| 0.30 | 0.983, 1 | 0.935, 37 |
| 0.50 | 0.983, 0 | 0.934, 33 |
| **0.80** | 0.981, 0 | 0.932, 17 |
| 0.90 | 0.981, 0 | 0.931, 12 |

All prototype. The recall-maximising rule would take a value near 0.30, because it does not look at traps. A fixed 0.80 gives up about 0.002 to 0.003 recall for half the traps. I saw this table before fixing the value, so it is a choice informed by validation, like the word lists. It lowers the primary metric and cannot inflate it. The owner confirmed on 2026-12-22 that a fixed threshold is within the preregistered freedoms (section 9).

The engine prints its final spans with score 1.0. The operating rule in `pii/operate.py` would still choose among three label sets, and one of them drops the label `date`. The engine does not go through that search: its setting is fixed as label set `all` and threshold 0.

The scorer has no type for the engine's labels `date` and `id`, so the secondary measure "found with the right type" reads 0 for dates of birth and for most identifiers. No claim uses that measure. The primary metric and the floors ignore the label.

## 6. What each part buys

At threshold 0.80, validation (prototype):

| Variant | Primary | G precision | TAB precision | Traps |
|---|---|---|---|---|
| Full engine | 0.981 | 0.996 | 0.899 | 0 |
| No trap filter | 0.981 | 0.979 | 0.898 | 58 |
| No widening | 0.965 | 0.995 | 0.944 | 5 |
| No consistency step | 0.980 | 0.996 | 0.924 | 0 |
| No name and address cues | 0.967 | 0.996 | 0.789 | 0 |
| No tagger | 0.924 | 0.996 | 0.955 | 0 |

The consistency step adds little on this benchmark. It stays because the plan requires it and because a claim and its quotes repeat the same names.

Weakest types with the full engine: address and passport 0.93, card, national ID and tax ID 0.96. In the transfer check: username 0.61, tax ID 0.64, employee ID 0.66, national ID 0.73, case ID 0.80. These depend on cue words, so they are where the test set can hurt. Non-English documents reach 0.89 with the tagger and 0.34 without it.

On the 887 TAB train documents outside the validation sample, the rules without a tagger give direct recall 0.935 at precision 0.936 (prototype).

## 7. Laptop, larger hardware and missing model

| | Int8 tagger on a 5.8 GB laptop | Basis |
|---|---|---|
| Weights | about 172 MB | file size of a third-party int8 export |
| Peak memory | 400 to 500 MB | estimate; the 32-bit model in PyTorch peaks at 1,248 MB (committed) |
| p95 per 1,000 characters | 200 to 400 ms | estimate; the 32-bit model in PyTorch takes 637 ms (committed) |
| Rules alone | about 4 ms per 1,000 characters | estimate, from the pattern run in section 4 |

- **Loading.** The tagger loads on the first share preview, not at server start. It is never downloaded without a request: `lumen pull` fetches it. Before loading, free memory must cover the measured peak plus `HEADROOM_MB`. This needs a small new function in `guard.rs`, with the peak stored beside the model pin. The existing `guard::fits` asks for four times the file size plus 384 MB, about 1,070 MB here (computed), and would refuse the tagger on most small laptops.
- **Caching.** The share list assesses every claim on each request. Tagger spans are cached in memory by the SHA-256 of the text and the redactor version, at most 4,096 entries. The cache holds offsets and labels, no text.
- **Larger machines.** Every tier uses the same model, weights and threshold, so a preview and a package agree across machines. Larger tiers run more sessions and larger window batches. A larger tagger on Workstation and Server tiers might raise name recall. That is a hypothesis, and it would need its own validation and scored run.
- **No model, or too little memory.** Rules, cues, address shapes and the consistency step still run. The response says `redactor: "rules-1"` and lists possible names, as today.

## 8. Consent, privacy and API

- `redactor_version()` is `rules-1` or `rules-1+<model id>@<first 8 of the weights SHA-256>`. `rules-1` becomes `rules-2` when a pattern or word list changes.
- The version is added to the parts hashed into `content_hash`. A consent given under another redactor then no longer matches, the item becomes `stale`, and the existing 409 and `StaleConsent` paths ask for a new preview. No migration is needed. All existing consents become stale once, as the plan intends.
- `ShareItem` gets `redactor: String`, and the share card shows it. When it is rules only, the card says that names may be missed.
- Preview, consent and packaging, on the server and in the CLI, use one shared `Redactor`.
- No text leaves the machine. Logs and traces contain kinds, counts and timings only.

## 9. Owner decisions

Decided on 2026-12-22.

1. **Where the int8 file lives.** Approved: one public Hugging Face repository under the project's account. `lumen pull` needs a public URL, and the model's author publishes no int8 file under 200 MB. The repository holds only the converted tagger that section 5.1 picks, its tokenizer and config, the upstream licence and attribution, the pinned upstream revision, the conversion recipe and SHA-256 hashes. It holds nothing trained by Lumen, no dataset text and no private files. The upload waits until the CI measurements have picked the model and its licence is verified. Lumen pins the repository revision and the hash. Until then the engine works from a local folder and ships in rules-only mode.
2. **The fixed threshold.** A threshold fixed at 0.80 counts as "the same three freedoms or fewer", because nothing is fitted.
3. **Power.** The preregistration asks for 80% power at a true difference of 0.03 before the run. It is 33% for the preregistered pair (committed). For the engine and the best rival it is 60%, or 49% with the +0.03 point condition (both prototype). TAB cannot be enlarged. The one scored run goes ahead despite the shortfall.

Decisions 2 and 3 are recorded in [addendum 1](../prereg/2026-12-22-redaction-addendum-1.md). It must be reviewed and merged before any test data is generated.

## 10. Before the scored run

The build stops and reports, without tuning further, if the Rust engine with the int8 model misses any of these on the full validation run:

- primary recall at least 0.96;
- precision at least 0.85 on both halves;
- at most 10 trap false positives per 1,000;
- every preregistered floor;
- parity, size, memory and latency limits from section 5.

The scored run is a separate, manually started workflow. It checks the SHA-256 of the preregistration, takes the test seed from it, uses the rivals' stored settings from `scores.json`, and runs Lumen's old redactor from commit ff80d68 as `lumen-main`. The validation workflow does the same from the first build PR on, because `redact` changes there and `lumen-main` has to stay the redactor that was preregistered. It refuses to start if a result file exists. A miss is published. Fine-tuning a tagger needs its own preregistration.

## 11. Differences from the plan

| Plan, Stage 3 | This design | Reason |
|---|---|---|
| Thresholds per kind, fitted by the rivals' rule (item 6) | One fixed threshold, 0.80 | Section 5.4. Confirmed by the owner |
| On overlapping windows the higher score wins (item 4) | Same span and label: higher score. Other overlaps are joined | A join never uncovers a character |
| National IDs with check digits (item 3) | Cue words and shapes, no check digit | A wrong digit must not stop a redaction |
| knowledgator edge in the bake-off if it is easy to port (item 5) | Left out | Section 5.1 |
| `redactor: "rules"` without a model (item 8) | `redactor: "rules-1"` | A changed rule list must also ask for a new preview |

## 12. Rejected

| Option | Reason |
|---|---|
| Use all tagger labels | Rules already cover the structured types, at higher precision than any model (prototype) |
| Ship the best rival | 1,228 MB of weights, 3,071 MB peak, p95 2,988 ms per 1,000 characters (committed). Too large for the laptop |
| Rules only | 0.924 on validation, but 0.866 in the transfer check, below the rival's 0.883 (prototype) |
| Two taggers together | Twice the memory and time, and names are already at 0.97 (prototype) |
| Checksum as a gate | Loses misspelt and partial values, section 3 |
| Per-label thresholds | Uses up freedoms for labels the engine does not read |
| A trap limit in the operating rule | Changes the preregistered rule |
| A local language model | Too slow and too large here, and the project rules it out |

## 13. Limits and disclosure

- While preparing this design I printed `python/lumen_lab/pii/templates.py`, which contains the committed `TEST` templates. No test document was generated or read, and no word list was taken from those templates. The lists come from the `fit` and `validation` templates, validation misses and public lists of street suffixes and company forms. The builder must not open the `TEST` bank.
- The word lists are English, with a few European company forms and particles.
- The engine redacts any group of 7 or more digits. In a shared package this is preferred to a leak.
- Quasi-identifiers in TAB, such as dates and places, are not a goal: direct identifiers are.

## Appendix A. Prototype source

This is the prototype that produced every prototype figure above. `engine.py` holds the view, shapes and cues; `engine2.py` holds names, addresses, the trap filter and the consistency step. In `names`, the span kind is `n` for a name and `a` for an address. Company forms match only in capitalised or upper-case form, so `Inc` and `INC` match and `as` does not. `WORKS_FIT` is used by the transfer check only.

The step between the two files is short: map the rule spans to the view, keep tagger spans as listed in 4.4, call `names` on them, add `cues`, add `spread` over all three, and map back to the original text.

### `engine.py`

```python
import re
F={ord('０')+i:chr(48+i) for i in range(10)}
ZW=set('\u200b\u200c\u200d\u2060\ufeff\u00ad')
SP=set('\u00a0\u202f\u2007\u2009')
DASH=set('\u2010\u2011\u2012\u2013\u2212')
def view(t):
    out=[];m=[]
    for i,c in enumerate(t):
        if c in ZW: continue
        if c in SP:c=' '
        elif c in DASH:c='-'
        elif ord(c) in F:c=F[ord(c)]
        out.append(c);m.append(i)
    m.append(len(t)); return ''.join(out),m
def nd(s): return sum(c.isdigit() for c in s)
MON=r'(?:Jan(?:uary)?|Feb(?:ruary)?|Mar(?:ch)?|Apr(?:il)?|May|June?|July?|Aug(?:ust)?|Sep(?:t(?:ember)?)?|Oct(?:ober)?|Nov(?:ember)?|Dec(?:ember)?)'
TLD=r'(?:com|net|org|edu|gov|io|co|info|biz|dev|app|me|eu|uk|us|de|fr|es|it|al|nl|be|ch|at|pl|pt|se|no|dk|fi|ie|cz|gr|ro|hu|tr|ru|ua|ca|au|nz|in|jp|cn|br|mx|za)'
ISO=re.compile(r'\d{4}-\d{2}-\d{2}(?:T[\d:]+Z?)?$')
VERSION=re.compile(r'v?\d{1,3}\.\d{1,3}\.\d{1,4}$')
STAMP=re.compile(r'\d{4}-\d\d-\d\d[T ]\d\d:\d\d(?::\d\d)?Z?')
def num_ok(s):
    return nd(s)>=7 and not ISO.match(s)
R=lambda k,p,ok=None,g=0,f=0:(k,re.compile(p,f),ok,g)
STRONG=[
 R('secret',r'\b(?:sk|pk|rk)-[A-Za-z0-9_-]{12,}|\bgh[pousr]_[A-Za-z0-9]{12,}|\bAKIA[0-9A-Z]{6,16}\b|\beyJ[A-Za-z0-9_-]{8,}(?:\.[A-Za-z0-9_-]+){0,2}'),
 R('secret',r'\b(?:password|passwd|passphrase|secret|token|api[_ -]?key)\s*[:=]\s*([^\s,;]+)',None,1,re.I),
 R('secret',r'\bbearer\s+([A-Za-z0-9._~+/=-]{6,})',None,1,re.I),
 R('secret',r'\b[A-Za-z0-9_+/=-]{32,}',lambda s:nd(s)>0 and any(c.isalpha() for c in s)),
 R('url',r'\b(?:(?:https?|ftp|file)://|www\.)[^\s<>"\'()\[\]]*[^\s<>"\'()\[\].,;:!?]',None,0,re.I),
 R('url',r'(?<![@\w.-])(?:[a-z0-9-]+\.)+'+TLD+r'/[^\s<>"\'()\[\]]*[^\s<>"\'()\[\].,;:!?]',None,0,re.I),
 R('url',r'(?<![\w/.])(?:users?|u|profiles?|people|members?|accounts?|in)/[A-Za-z0-9_-]+(?:\.[A-Za-z0-9_-]+)*',None,0,re.I),
 R('email',r'[^\W_][\w.%+-]*@[^\W_][\w-]*(?:\.[^\W_][\w-]*)+'),
 R('email',r'[^\W_][\w.%+-]*\s?[\[(]\s?at\s?[\])]\s?[\w-]+(?:\s?(?:[\[(]\s?dot\s?[\])]|\.)\s?[\w-]+)+',None,0,re.I),
 R('email',r'[^\W_][\w%+-]*(?:\.[\w%+-]+)+@(?!\w)'),
 R('ip',r'\b(?:\d{1,3}(?:\.|\[\.\])){3}\d{1,3}\b'),
 R('ip',r'\b(?:[0-9a-f]{1,4}:(?::)?){3,8}[0-9a-f]{0,4}',lambda s:nd(s)>=3 and s.count(':')>=3 and not re.match(r'\d\d:\d\d',s),0,re.I),
 R('iban',r'\b[A-Z]{2} ?\d{1,2}(?:[ .-]{0,3}[A-Z0-9]{1,4}){3,10}\b',lambda s:nd(s)>=8 and sum(c.isalnum() for c in s)>=15),
 R('number',r'(?<![\w$€£.,])(?:\+ ?|00)?\(?\d(?:[ .()/-]{0,3}\d){6,24}(?![\w])',num_ok),
 R('case_id',r'(?<![\w/])\d{2,6}/\d{2}(?![\w/])'),
 R('id',r'\b[A-Z]{1,6}[- ]?\d{5,12}[A-Z]{0,3}\d{0,3}\b'),
 R('id',r'\b[A-Z]{1,6}-\d{2,6}(?:-\d{2,8})+\b'),
 R('id',r'\b[A-Z]\d{2,4}(?:-\d{3,5}){1,3}\b'),
 R('id',r'\b[A-Z]{2} ?(?:\d{2} ?){3}[A-D]\b'),
 R('id',r'\b[A-Z]{5,6}\d{2}[A-Z]\d{2}[A-Z]\d{3}[A-Z]\b'),
 R('handle',r'(?<![\w@])@[A-Za-z0-9_-]{3,}'),
 R('name',r'\b(?:Mr|Mrs|Ms|Mx|Dr|Prof|Sir|Lord|Judge|Justice)\.?\s+((?:[A-Z]\.(?:[ -]?[A-Z]\.)*\s*)?\w[\w\'’-]+(?:\s+(?:(?:van|von|de|den|der|la|le|el|al|bin|di|da|dos|du|zu)\s+)*[A-ZÀ-ÞĀ-Ž][\w\'’-]+){0,4})',lambda s:s[0].isupper(),1),
]
DATE=r'(?:\d{1,2}[ ./-]\d{1,2}(?:[ ./-]\d{2,4})?|\d{1,2}(?:st|nd|rd|th)?\s+'+MON+r'\.?,?\s+\d{4}|'+MON+r'\.?\s+\d{1,2},?\s+\d{4}|\d{4}-\d\d-\d\d)'
IDV=r'(?=[A-Za-z0-9./ @-]{0,30}?\d)(?:[A-Za-z]{0,6}[-. ]?)?[A-Za-z]{0,6}\d[A-Za-z0-9]*(?:(?:[ ./-]| - )[A-Za-z]{0,3}\d[A-Za-z0-9]*|(?:[ ./-])[A-Z]{1,3}\b)*'
GAP=r'''(?:[\s:=;|/#"'(]|\b(?:is|was|no|number|num|nr|id|ref|reference|the|a|on|in|to|under|of|file|from|at|entry|reads|holder|address|against|now|used|as|by|and)\b\.?){0,8}'''
def cue(words): return re.compile(r'(?<![A-Za-z])(?:'+words+r')(?![A-Za-z])'+GAP,re.I)
CUES=[
 ('dob',r'born|birth(?:day| ?date)?|date of birth|dob|d\.o\.b\.?',DATE),
 ('id',r'iban|account|acct|a/c|bank|credit|debit|visa|mastercard|amex|card|payment|sort code|routing',IDV),
 ('id',r'ssn|social security|national[_ ](?:id|insurance)|ni|identity|identification|tax(?:payer)?(?:_id)?|fiscal(?: code)?|tin|vat|nino',IDV),
 ('id',r'passport|travel document|licen[cs]e|permit|dl|driver(?:\'s)?|badge|emp(?:loyee)?(?:_id)?|staff|payroll|customer(?:_id)?|client|member(?:ship)?|case(?:_id)?|ticket|claim|incident|docket|matter|application|mrn|medical[_ ]record|record|patient|chart|hospital|health',IDV),
 ('phone',r'phone|tel(?:ephone)?|mobile|fax|call|dial|ring|text|reach|contact|clinic on|cell|voicemail|callback',IDV),
 ('ip',r'ip(?: address)?|host|server|ping|traffic from|login came from|source ip|sits at',r'(?:\d{1,3}\.){2}\d{1,3}|[0-9a-f]{1,4}(?::[0-9a-f]{0,4}){2,7}'),
 ('username',r'user(?:name)?|login|handle|sign in as|commits by|grant|ban account|logged in as',r'@?[A-Za-z][A-Za-z0-9_.-]*\d[A-Za-z0-9_.-]*|@[A-Za-z0-9_.-]{3,}'),
 ('secret',r'password|passphrase|secret|token|api key|pin|key',r'(?=\S*\d)(?=\S*[A-Za-z])\S{6,}|(?=\S*[!#%&*?])\S{5,}'),
 ('email',r'e-?mail(?: address)?|mailbox|write to|send invoices to|replies should reach|copy|bounce from',r'[\w%+-]+(?:\.[\w%+-]+)*@?'),
]
CUES=[(k,cue(c),re.compile(v,re.I if k in('ip','dob') else 0)) for k,c,v in CUES]
def bad_id(s):
    return bool(ISO.match(s) or VERSION.match(s))
def rules(t):
    v,m=view(t); out=[]
    stamps=[x.span() for x in STAMP.finditer(v)]
    def inst(a,b): return any(a<y and b>x for x,y in stamps)
    for k,p,ok,g in STRONG:
        for x in p.finditer(v):
            a,b=x.span(g)
            if (ok is None or ok(v[a:b])) and not inst(a,b): out.append((m[a],m[b-1]+1,1.0,'rule:'+k))
    for k,c,val in CUES:
        for x in c.finditer(v):
            y=val.match(v,x.end())
            if not y or y.end()==y.start(): continue
            a,b=y.span(); s=v[a:b].rstrip(' .-,;/'); b=a+len(s)
            if k=='email' and not ('@' in s or '.' in s): continue
            if k in('id','phone') and (nd(s)<2 or bad_id(s) or re.match(r'\d{4}$',s) and s[:2] in('19','20')): continue
            if inst(a,b): continue
            out.append((m[a],m[b-1]+1,0.9,'cue:'+k))
    return out
```

### `engine2.py`

```python
import re, engine as E
from engine import view,nd,DATE,IDV,MON
CAP=r"[A-ZÀ-ÞĀ-ŽË][\w'’.-]*"
PART=r"(?:van|von|der|den|de|del|della|di|da|dos|du|la|le|zu|e|i|ter|bin|al|el|des|dell'|d')"
W=rf"(?:{CAP}|{PART}(?=\s))"
UKPC=r"[A-Z]{1,2}\d[A-Z\d]? ?\d[A-Z]{2}"
PC=rf"(?:{UKPC}|[A-Z]{{2}} \d{{5}}(?:-\d{{4}})?|\d{{4,6}})"
STREETW=r"(?:street|st|road|rd|avenue|ave|lane|ln|drive|dr|way|court|ct|place|pl|square|sq|junction|jct|station|airport|bridge|park|plaza|terrace|crescent|boulevard|blvd|highway|hwy|parkway|pkwy|tunnel|harbou?r|hospital|school|university|college|library|museum|stadium|theatre|theater|building|tower|hall|centre|center|mall|market|hill|valley|lake|river|island|mountain|bay|beach|circle|gardens?|grove|heights|mews|close|roundabout|interchange|memorial|foundation|award|prize|institute|church|cathedral)"
ORG=r"(?:inc|ltd|llc|llp|plc|corp|corporation|co|company|gmbh|ag|kg|ohg|se|sa|sas|sarl|srl|spa|s\.p\.a|s\.a|bv|b\.v|nv|n\.v|ab|as|oy|sh\.p\.k|shpk|group|holdings?|partners|brothers|bros|bank|industries|associates|sons|ventures|capital|technologies|systems|solutions|labs?|motors|airlines|e hijos|et fils|hermanos)"
WORKS_FIT=r"(?:reading|reads|read|novel|book|film|movie|play|opera|album|song|poem|titled|entitled|biography of|watch(?:ed|ing)?)"
WORKS=WORKS_FIT[:-1]+r"|cop(?:y|ies) of|edition of|performance of|adaptation of|author of|chapter of)"
ADDR=[re.compile(p) for p in (
 rf"(?<![\w.,/-])\d{{1,5}}[A-Za-z]?,? (?:{W}[ ,]+){{1,8}}?{PC}(?:,? {CAP}(?:[ -]{W}){{0,3}})?(?!\w)",
 rf"(?<![\w-])(?:{W} ){{1,5}}?\d{{1,5}}[a-z]?,? {PC} {CAP}(?:[ -]{W}){{0,3}}",
 rf"(?<![\w-]){CAP}(?:[ -]{W}){{0,3}} \d{{1,5}}[a-z]?,? \d{{4,5}} {CAP}(?:[ -]{W}){{0,3}}")]
LN=E.cue(r'(?:full |first |last |sur|family |contact |customer |patient |tenant )?name|applicant|patient|tenant|signed|signatory|holder|attn|attention')
LA=E.cue(r'(?:home |postal |mailing |street |billing |shipping |delivery )?address|residence|resides at|lives at|lives in|moved to|ship to|deliver to')
NV=re.compile(rf"{CAP}(?:,? {W}){{0,4}}")
AV=re.compile(rf"(?:\d{{1,5}}[A-Za-z]? )?{W}(?:[ ,]+(?:{W}|\d{{1,6}}[A-Za-z]?|{UKPC})){{0,9}}")
STOP=set("The This That These Those We He She It They You Your My Our His Her Its If When On In At To From For And But Or No Note Please Also Yes Status Ask Contact Mr Mrs Ms Dr Dear Hi Hello Update Section Paragraph Article".split())
MONTHS=re.compile(MON+r'$')
def names(v,sp,works=WORKS,widen=True,filt=True):
    out=[]
    sp=sorted(sp); g=[]
    for a,b,s,k in sp:
        while a<b and not v[a].isalnum(): a+=1
        while b>a and not v[b-1].isalnum(): b-=1
        if a>=b: continue
        if widen and a>0 and v[a-1].isalnum() and not any(x[1]>=a-1 and x[0]<a for x in g) and k=='n':
            pass
        while a>0 and (v[a-1].isalnum()or v[a-1]in"'’"and a>1 and v[a-2].isalnum()): a-=1
        while b<len(v) and (v[b].isalnum() or v[b]in"'’" and b+1<len(v) and v[b+1].isalnum()): b+=1
        if g and a-g[-1][1]<=3 and re.fullmatch(r"[\s,.'-]*",v[g[-1][1]:a]) and '\n' not in v[g[-1][1]:a]: 
            p=g[-1]; g[-1]=(p[0],max(b,p[1]),max(s,p[2]),p[3] if p[3]==k else 'a')
        else: g.append((a,b,s,k))
    for a,b,s,k in g:
        if widen:
            while True:
                x=re.search(rf"({CAP}|{PART})([ ,-]{{1,2}})$",v[max(0,a-30):a])
                if not x or x[1] in STOP or x[1][-1]=='.' and len(x[1])>3: break
                na=a-len(x[0]); 
                if na>0 and v[na-1].isalnum(): break
                if na==0 or v[max(0,na-2):na] in('. ','\n') : 
                    if x[1] in STOP: break
                a=na
            while True:
                x=re.match(rf"[ -](?:({PART}) )?{CAP}|, (?={CAP})(?:{CAP})(?=[ .\n]|$)",v[b:b+40]) if k=='n' else re.match(rf"[ ,-]{{1,2}}(?:{W}|\d{{1,6}}[a-z]?|{UKPC})",v[b:b+40])
                if not x: break
                w=x[0].strip(' ,-').split()[-1]
                if w in STOP: break
                b+=len(x[0].rstrip('.'))
        t=v[a:b]
        if filt:
            pre=v[max(0,a-40):a]; post=v[b:b+30]
            if not nd(t):
                if re.search(rf"(?i)\b{STREETW}\.?$",t) or re.match(rf"(?i)['’]?s? {STREETW}\b",post): continue
                if k=='a' and not re.search(PC,post[:12]) and len(t.split())<=3 and not re.search(r'(?i)address|live|resid|moved',pre): continue
            if ORGR.search(t) or ORGP.match(post) or re.search(r"\w ?& ?\w",t) or re.match(r" ?& ?[A-Z]",post) or re.search(r"[A-Z][\w.]* ?& ?$",pre): continue
            if re.search(rf"(?i)\b(?:shares?|stock|bonds|branch|ceo) (?:of|in|at) $",pre): continue
            if works and re.search(rf"(?i)\b{works} [\"“'«]?$",pre): continue
        out.append((a,b,s,'m:'+k))
    return out
def cues(v,ex): 
    out=[]
    for c,val,k in((LN,NV,'name'),(LA,AV,'address')):
        for x in c.finditer(v):
            y=val.match(v,x.end())
            if not y: continue
            sep=v[x.start():x.end()]
            if k=='name' and not re.search(r'[:=|]',sep): continue
            t=y[0]; 
            if t.split()[0].strip(',.') in STOP or '\n' in t: t=t.split('\n')[0]
            if not t or t.split()[0].strip(',.') in STOP: continue
            if k=='address' and not (re.search(r'[:=|]',sep) or nd(t)): continue
            out.append((y.start(),y.start()+len(t.rstrip(' ,.')),.9,'cue:'+k))
    for p in ADDR:
        for x in p.finditer(v): out.append((x.start(),x.end(),.8,'shape:address'))
    return out
def spread(v,sp):
    out=[];seen=set()
    for a,b,s,k in sp:
        t=v[a:b]
        if len(t)<5 or t in seen or '\n' in t: continue
        if k in('m:n','rule:name','cue:name'):
            for w in re.findall(r"[^\W\d_][\w'’-]{2,}",t):
                if w[0].isupper() and w not in STOP and w not in seen and w.lower() not in COMMON:
                    seen.add(w)
                    for x in re.finditer(rf"(?<!\w){re.escape(w)}(?!\w)",v): out.append((x.start(),x.end(),s,'doc:name'))
        elif k[:2]!='m:' :
            seen.add(t)
            for x in re.finditer(rf"(?<!\w){re.escape(t)}(?!\w)",v): out.append((x.start(),x.end(),s,'doc:'+k))
    return out
COMMON=set("will may mark art grant rose hope faith grace bill frank young long short king bishop judge court state north south east west green brown black white case house park hill wood stone field".split())
_o=ORG[3:-1].split('|'); _alt='|'.join(sorted({w for x in _o for w in((x.upper(),x[0].upper()+x[1:]) if '\\' not in x and '?' not in x else (x.upper().replace('\\S','\\s'),x[0].upper()+x[1:]))},key=len,reverse=True))
_alt=_alt.replace('LABS?','LABS').replace('HOLDINGS?','HOLDINGS').replace('S\\.P\\.A','S\\.P\\.A')
ORGR=re.compile(rf"\b(?:{_alt})\.?$"); ORGP=re.compile(rf",? (?:{_alt})\b")
```
