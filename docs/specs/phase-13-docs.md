# Phase 13: documentation and polish

## Problem

A stranger who opens the repository meets a README written milestone by milestone: a quickstart for the web app, then a proof table, then four tools in their own sections, then a status list. The four ways in (the `lumen verify` command, the verifying OpenAI proxy, the `lumen-verify` Python package and the GitHub Action) and the three assurance presets are scattered across the guide. Numbers in the README carry their label type, but nothing checks that each one still matches a claims-ledger row, so a README edit can drift from the ledger without anyone noticing. There is no method write-up, no governance file and no contributor sign-off rule.

## Requirements

- R1. The README opens with what Lumen checks and the four paths, each with one runnable command and a link to its guide section. A table names the assurance presets (`standard`, `high`, `exact`) and the certificate presets (`certified`, `high`) with what each checks and its measured status, including the misses (T9, T10, `high` not certifiable).
- R2. Every README number links to a claims-ledger row anchor (`docs/claims-ledger.md#claim-N`) or to a test file, and keeps the row's label type. The README states no number the linked row does not state.
- R3. A checker, run in CI, fails when (a) a README block with a number or in a claim section has no ledger-row or test link, (b) a number in a ledger-linked block is absent from every linked row, (c) a ledger-linked block names none of the linked rows' label types, (d) a linked row or file does not exist. Version requirements (`Rust 1.92`, `Python 3.13`, `Node 20`) and the licence name `Apache-2.0` are the only exempt numbers and are listed in the checker. The checker also runs on the launch drafts in `docs/launch/`, where ledger links are relative (`../claims-ledger.md#claim-N`).
- R4. The guide gains a "Paths" part with one page per path: what it checks, input, output, presets, exit codes or status codes, limits, and the ledger rows that bear on it. Pages link to the existing quickstart pages rather than repeat them.
- R5. A method write-up in `docs/method/` in paper form: problem, system, evaluation protocol (label types, pre-registration, frozen splits, the ledger), results, threats to validity. Each results table is regenerated from committed data by `lumen-lab method-tables`; a test fails when the paper's tables differ from the regenerated ones. No script reads a frozen held-out or lock split or reruns an evaluation; T9 is recomputed from its committed counts in `benchmarks/reference/t9.json` only.
- R6. Community files: issue templates for docs and claims corrections next to the existing bug and feature templates, a pull-request template that asks for sign-off and ledger rows, `GOVERNANCE.md`, and `docs/contributing/dco.md` with the Developer Certificate of Origin 1.1 and the sign-off rule. The licence stays Apache-2.0. `CONTRIBUTING.md` is owner-edited and is not changed here; merging the DCO text into it is an owner item.
- R7. Launch drafts in `docs/launch/`, each marked DRAFT, not posted, with every number linked to its ledger row as in the README.
- R8. Docs voice is neutral: no AI attribution in the prose, no superlatives, every number with its label type.

## Design

- Ledger anchors: the `#` cell of each ledger row becomes `<a id="claim-N"></a>N`. GitHub renders the anchor; the row text is unchanged.
- Checker: `lumen_lab/readme_claims.py`. Blocks are table rows, list items and paragraphs outside code fences and HTML blocks; table header and rule rows are skipped. Numbers are digit runs not inside code spans, link targets, link text of ledger links, autolinks or bare URLs, and not part of an identifier (`M42`, `v1.5`, `0.1` after `/`). Claim sections are "What it checks", "Assurance presets" and "Limits"; inside them every list item and table row needs a link, numbers or not. The "Licence" section is exempt. Label types are matched in canonical form (`human-labelled`, `model-judged`, `synthetic-retrieval-labelled`, `constructed`, `measured`, `simulated`). A test link is a local path under `test/` or `tests/`, or a file named `test_*`, `*_test.*` or `*.test.*`. Number matching ignores thousands separators. Entry point: `lumen-lab check-readme [README] [--ledger]`, exit 1 on any finding, each finding with its line number. Book pages link ledger rows with absolute GitHub URLs because mdBook serves only `src/`.
- Method tables: `lumen_lab/method_tables.py` builds four tables from committed files: exact assurance T10 (`benchmarks/results/exact-context.json`), certification T9 (`benchmarks/reference/t9.json`, counts only), citation audit agreement (`benchmarks/results/m25-citation-audit.json`), verifier backends on the RAGTruth fit sample (`benchmarks/bakeoff-v2/report.json`). Proportions and bounds are recomputed (one-sided Clopper-Pearson for T9 and T10, Wilson for the citation audit and guard false fires, as in their source reports) from counts with `lumen_lab.stats` and must equal the stored values to 1e-4. `--check docs/method/paper.md` compares the marked table blocks. The RAGTruth splits are fit, calibration and lock; there is no other held-out split.
- Paths part in `SUMMARY.md` after Quickstart: `paths/index.md`, `paths/cli.md`, `paths/proxy.md`, `paths/python.md`, `paths/action.md`.

## Tests

- `python/tests/test_readme_claims.py`: the real README passes; constructed READMEs fail for an unlinked number, a number not in the linked row, a missing label type, a missing row, a missing file; exempt requirements pass.
- `python/tests/test_method_tables.py`: regenerated tables equal the paper's; recomputed bounds equal stored ones.
- CI: the `python` job runs both through `pytest`; a named step runs `lumen-lab check-readme` so a failure names the README.
- mdBook builds with the new pages (docs workflow); local relative links in the new pages resolve (checked by the same test over `docs/book/src/paths/`).

## Owner items

- Merge `docs/contributing/dco.md` into `CONTRIBUTING.md` (owner file with uncommitted edits).
- Enable a DCO check on pull requests (GitHub App or ruleset; needs repository admin).
- Name maintainers in `GOVERNANCE.md` beyond the owner, if any.
- Review and post the launch drafts; choose venues and dates.

## Review

Elephant (the whole) and Goldfish (a reader with no context), two passes.

Pass 1

1. Issue: the first draft let the checker accept any link to `docs/claims-ledger.md`. Why: a link to the file proves nothing about which row backs the number. Scenario: a README edit changes 0.893 to 0.93 and still links the ledger; the check passes. Change: links name a row anchor, and every number must appear in a linked row (R2, R3b).
2. Issue: the method scripts were to recompute T9 from per-answer verdicts. Why: those verdicts come from the lock split, which must not be read again. Scenario: a reproduction run reads lock answers and burns the split. Change: T9 is recomputed from the committed counts in `t9.json` only (R5).
3. Issue: CONTRIBUTING.md was the natural home for the DCO. Why: it is an owner file with uncommitted edits. Scenario: a commit stages the owner's half-finished text. Change: the DCO lives in `docs/contributing/dco.md`; merging is an owner item (R6).

Pass 2

4. Issue: the Goldfish read "assurance presets" and "certificate presets" as one list, because both use the word `high`. Why: `--assurance high` is a verifier cascade; `certify --preset high` is α = δ = 1%. Scenario: a reader thinks `--assurance high` gives a 1% risk guarantee. Change: R1 puts them in two tables and says the cascade is not certifiable at either level.
5. Issue: README intervals such as [0.859, 0.925] are not in the ledger rows. Why: R3b would fail them, and adding them to the ledger without review changes the ledger's claims. Scenario: the checker forces a ledger edit to keep an interval. Change: the README keeps headline figures that the ledger states; intervals stay in the results files it links.
