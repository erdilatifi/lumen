# Phase 8 spec review

Elephant–Goldfish review of `phase-08-certification.md`. Two passes; the second found nothing that changes the design, so a third was not needed.

## Pass 1 (Goldfish: read the spec alone, no context)

### F1. The lock bound's δ is not stated against the calibration δ/2

- Issue: §4.10 says "the Clopper-Pearson upper bound at δ" while the calibration tables test each step at δ/2.
- Why: a reader may think the lock read should also use δ/2, or that using δ is a loosened test.
- Scenario: a later review recomputes the lock bound at δ/2 = 2.5% and reports a different T9 number.
- Change: §4.10 now says the lock read tests one hypothesis at the frozen τ, chosen without lock data, so the full δ applies; δ/2 belongs to the fixed sequence on calibration only.

### F2. The T9 population is not named

- Issue: §4.10 says "the released lock answers" without saying which answers enter.
- Why: the lock split holds several answers per question group; Phase 7 ran the primary answers only.
- Scenario: a run over all lock answers is compared to the calibration result on primary answers.
- Change: §4.10 names the 360 lock primary answers from the frozen manifest.

### F3. Natural controls are never scored

- Issue: §4.4 requires controls drawn from sentences the verifier would release, but natural items from `--natural` never pass through `lumen verify`.
- Why: a natural control the verifier would reject is not the kind of error a certificate has to catch, and would make m_u describe the wrong errors.
- Scenario: most natural controls are blatant, reviewers catch them all, m_u looks small, and the bound is too loose on the errors that are actually released.
- Change: `sample --natural` adds natural candidates to `requests.jsonl`; `build` keeps a natural control only when its planted sentence would be released at the loosest grid point. Synthetic controls start from a sentence released before the edit; the edit itself is not re-scored, which §9 now states.

### F4. Binding at load needs the escalation backend before it loads

- Issue: §4.7 computes the binding before any request, but Phase 7 loads the escalation backend lazily.
- Why: the escalation SHA-256 would be unknown at start.
- Scenario: `verify --certificate` on the cascade refuses every valid certificate as stale.
- Change: §4.7 computes the binding from the pinned backend specs (name and pinned ONNX SHA-256), which are known without loading weights.

### F5. Reviewer independence is assumed, not enforced

- Issue: §4.8 does not say whether one reviewer can read the other's labels.
- Why: union-of-two only corrects misses when the two reviewers label independently.
- Scenario: reviewer B opens A's labels through the API and copies them; joint misses rise and are hidden.
- Change: `GET /v1/certify/items` returns only the requesting reviewer's own labels; there is no route that lists another's.

## Pass 2 (Elephant: read with the roadmap, the lab guard and Phase 7)

### F6. Lock prereg field format

- Issue: the lab guard reads `config_sha256`, `threshold`, `calibration_read` and `milestone` as `key: value` lines, each exactly once.
- Why: a prereg that states `threshold` twice (say, once per preset) is refused at read time, after the commit.
- Scenario: the prereg lists the `certified` and `high` thresholds on two `threshold:` lines and the export fails.
- Change: §4.10 states one `threshold:` line; the descriptive `high` bound is computed at the same τ.

### F7. Exit code

- Issue: §4.7 uses CLI exit 5 without checking it is free.
- Why: exit codes 2–4 are taken (`INPUT_ERROR`, `MODEL_MISSING`, `DOES_NOT_FIT`).
- Scenario: none; 5 is free.
- Change: `CERTIFICATE_REFUSED = 5` is added beside the others.
