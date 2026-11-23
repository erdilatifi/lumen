# Phase 3 spec review: Goldfish passes

Each pass was run by an isolated reviewer with no memory of earlier drafts. It read the spec and the code and scored readiness from 0 to 10. A score below 8 meant another pass, with at most 3 passes.

| Pass | Draft reviewed | Score |
| --- | --- | --- |
| 1 | 1 | 5/10 |
| 2 | 2 | 6/10 |
| 3 | 3 | 5/10 |

## Pass 1 (draft 1, 5/10)

| # | Issue | Resolution in draft 2 |
| --- | --- | --- |
| 1 | The sizing treated the six responses per question as independent draws. | Sizing counts groups. One primary response per group is drawn from the salt, and Clopper-Pearson runs on primaries only. |
| 2 | A lock read exported requests without labels, so Phase 8 could not score it without a second read. | One read writes records with labels and the matching requests as one bundle. Scoring takes its input only from that bundle. |
| 3 | The milestone guard was a string any caller could pass. | The milestone must also appear in a committed, clean pre-registration. Draft 3 makes it a field of that file. |
| 4 | The log write order was unspecified and `--split all` was not guarded. | `started` is logged before records leave memory, and `all` is refused. |
| 5 | The access log was not tamper-evident. | Entries form a SHA-256 hash chain, and `reference-audit --against REF` checks the log against git. |
| 6 | The fingerprint froze records but not the manifest, plan, salt or loader. | The freeze entry holds `manifest_sha256`. The manifest holds the loader, plan and fingerprints, and `reference-check` verifies all of them. |
| 7 | The salt was drawn at freeze time and could be re-rolled. | Commit-reveal: the pre-registration commits `salt_sha256`. Draft 3 replaces this with a secret plus a public beacon. |
| 8 | The score map tied every non-supported sentence at 0. | Non-releasable verdicts score `score − 1`, which keeps the ranking inside each band. |
| 9 | Sentence and answer labels disagreed on which errors count. | Both come from the human spans. An answer is hallucinated if it has any span, and a sentence is unsupported if it overlaps one. |
| 10 | Coverage at risk picked its threshold on fit, and the bound beside it ignored the selection. | It is labelled descriptive and selected on fit. Clopper-Pearson is reported only at the fixed verdict point. |
| 11 | Calibration had no guard, and fit was undersized. | Calibration reads need a committed pre-registration. Fit has a floor of 100 groups. |
| 12 | The manifest committed a lock label statistic before Phase 8. | Held-out counts in the manifest exclude label statistics. The pre-freeze profile of the whole QA set is disclosed in the devlog. |
| 13 | Grouping missed shared passages. | A passage key joined the union-find. Draft 3 hashes each passage on its own. |
| 14 | The ledger label type and the `c_plan` choice were unclear. | Ledger rows say `external human-labelled` for labels and `measured` for scores. `c_plan = 0.2` follows the roadmap's table. |
| 15 | Several requirements were not testable or had no test. | §9 maps each requirement to a test. |
| 16 | The licence handling conflicted with the project's direction. | The terms are recorded. MS MARCO's non-commercial limit is owner item O1, and it blocks shipped thresholds. |

## Pass 2 (draft 2, 6/10)

| # | Issue | Resolution in draft 3 |
| --- | --- | --- |
| 1 | The lock guard was vacuous: any committed file that mentions the milestone passed. | The pre-registration must state `milestone`, `config_sha256`, `threshold` and `calibration_read` as fields. `calibration_read` must be the output hash of a completed calibration read under the same configuration. |
| 2 | The split could be re-rolled or ground, either by a new secret before commit or by deleting an uncommitted manifest. | The salt is `sha256(secret:randomness)` from a drand round that is published after the pre-registration commit. A new freeze is refused once any held-out read exists. |
| 3 | A failed lock read freed the lock after labels might already be on disk. | Export writes temporary files and renames them only when both are complete. A failure logs `exposed` and `bytes_written`, and an exposed failure counts as the read. |
| 4 | Freeze-before-score and log integrity were procedural only. | Reads need the manifest and log committed and clean. An `O_EXCL` lock file serialises reads, and CI runs the audit against the freeze commit. The remaining limits are stated. |
| 5 | Answer AUROC was confounded by length and by the generating model. | Length controls (sentences, characters) and per-model AUROC are reported beside every AUROC, under a wording rule. |
| 6 | The release rule counted `uncertain` sentences, which Lumen never shows. | That curve is labelled hypothetical. A supported-only curve is added. |
| 7 | Grouping hashed the passage set as a whole and in order. | Each passage is a key of its own. Merges and the largest group are recorded, and the result is independent of order. |
| 8 | The statistical unit and the label noise were underspecified. | Calibration and lock count primaries only, and the fit bound is labelled descriptive. The IAA figures were measured before the third review, and `m_u` is stated as an assumption. |
| 9 | Bootstrap intervals hid resamples where nothing met the risk level. | Each estimate reports its dropped share, and the report header shows the largest. |

## Pass 3 (draft 3, 5/10)

The pass cap is reached. Draft 4 resolves every issue below and is final.

| # | Issue | Resolution in draft 4 |
| --- | --- | --- |
| 1 | The pre-registration could be stale against the code that ran the freeze, and nothing pinned that code. | The pre-registration commits `code_sha256`, and the freeze refuses other code. The commitments are anchored to the first commit that names all three fields. |
| 2 | The anchor time is a git commit time, which the committer sets. | Stated as a limit in §4.4 and §10. An external witness (a push to a public remote or an OpenTimestamps proof) is an owner item. |
| 3 | Nothing re-checked the beacon or the salt after the freeze. | The audit re-derives the salt from the secret and the beacon, checks the round time against the anchor, and `--beacon` compares the round with drand. BLS signature verification is left to drand's tools and is an owner item. |
| 4 | A reroll was possible by editing the commitments or committing a new manifest, and held-out quality counts leaked a statistic. | The audit reads the pre-registration's history and refuses more than one value per commitment. The manifest may be committed once. Held-out counts hold groups and answers only. |
| 5 | The check compared stored splits with stored fingerprints but never re-derived the assignment. | `reference-check` re-derives the assignment from the salt and reports `assignment` on a mismatch. Every export runs the audit first. |
| 6 | Calibration could be read once per configuration, which allows shopping across configurations, and the logged pre-registration hash was never audited. | Calibration is read once in total. The audit checks `prereg_sha256` against the file at the logged commit. A lock read needs a calibration read under the same `config_sha256`. |
| 7 | CI could not catch an early held-out read. | `reference-audit --no-heldout` fails on any calibration or lock read. CI runs it with full history until the milestone. |
| 8 | Wording, length confounding and scope were loose: per-model AUROC is not a stratified control, and the δ convention and T9 scope were implicit. | Answer AUROC within sentence-count bins and within generating model are reported. The δ/2 convention and the T9 scope are stated. |
| 9 | Smaller gaps: no check of one primary per group, NaN in the JSON, the requests file not tied to the read, unknown statuses only checked on some splits. | Baseline requires one primary per group. The JSON goes through `jsonable` with `allow_nan=False`. The requests file must match the logged `requests_sha256`. Unknown statuses fail on every split. |
