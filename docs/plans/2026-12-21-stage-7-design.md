# Stage 7 design: memory of failures

Design for Stage 7 of [`2026-12-20-next-level-build.md`](2026-12-20-next-level-build.md) (section "Stage 7. Memory of failures"). A builder can follow it without making a design choice. The acceptance tests are committed in [`python/tests/test_experiments_stage7.py`](../../python/tests/test_experiments_stage7.py); the Rust tests are named in PR 7.5.

**Goal:** no person or program repeats a failed experiment by accident.

## 1. Scope

In scope:

1. `benchmarks/experiments.jsonl`, an append-only log of experiments, and its validator `python/lumen_lab/experiments.py`.
2. `lumen-lab experiments validate`, `check` and `verify-commits`.
3. Guards on promotion, checked on each row and on each commit.
4. The backfill rows listed in section 8.
5. A step in each scored workflow that calls `check` before the scored run and prints the row it drafts.
6. `lumen learn failures`, a read-only product report: counts only, grouped by the existing error-routing table.

Out of scope:

- Writing rows from CI. The file changes only through a reviewed PR. A workflow prints and uploads a draft row; a person commits it with the result.
- Using power, sequential tests or multiplicity across the log to decide outcomes. Those are Stage 7b ideas (section 10). Stage 7 records outcomes as the committed files state them.
- New routing rules. The product report uses `lumen_stats::memory::route` unchanged.

### Deviations from the plan text

| Plan text | This design | Why |
| --- | --- | --- |
| Item 1 lists 22 fields | Adds `holdout`, `regression` and `approver` | Item 4 requires a holdout result, a regression result and a named human approver for every promotion. They need fields. |
| Item 5: group "by subsystem, using the existing error-routing table" | Human disagreements are grouped by routing target. Rejected claims are split by label state. Abstentions are counted by abstain reason under their own key, not routed. | The routing table takes a disagreement: a trusted label against the shipped verdict. An unlabelled rejection or an abstention has no such input. Mapping abstain reasons to subsystems would be a new routing table, which the plan does not ask for. |
| Item 3: check "same subsystem, config, data and model" | `data` and `model` are read from the config file. The config is compared by a hash of its canonical JSON. | The CLI takes only `--subsystem` and `--config`. |
| Item 3: "every new workflow of this plan calls it" | Every scored workflow calls it, including those that predate the plan, and `trainmcp submit` applies the same rule. | The failures the backfill records come from those workflows and from Kaggle kernels. A check only in new workflows would not stop their repeats. |
| Item 4 lists four guards for a promotion | Adds G4: the preregistration's first commit precedes the holdout result's first commit. | Rule 4 and the review checklist require it ("The preregistration commit precedes the run commit"); G4 makes it a tested guard. |

## 2. Row schema

One JSON object per line, UTF-8, `\n` line ends, no blank lines. Every key below is present in every row, in this order. Other keys are an error. `str` values are single-line and at most 400 characters. This keeps dataset text out.

| Field | Type | Null allowed | Rule |
| --- | --- | --- | --- |
| `id` | str | no | `E` followed by 4 digits. Unique. Strictly ascending in file order. |
| `date` | str | no | `YYYY-MM-DD`, a real date. For a backfill row: author date of the commit that first added the first `result_files` entry, or the `prereg` file when `result_files` is empty. |
| `subsystem` | enum | no | One of `SUBSYSTEMS` (below). |
| `failure` | str | yes | What went wrong that led to the experiment. |
| `root_cause` | str | yes | Confirmed cause only. A suspected cause goes in `next`, marked "suspected". |
| `hypothesis` | str | yes | The tested claim, as the preregistration words it. |
| `expected` | str | yes | The bar, as preregistered. |
| `change` | str | yes | What changed compared with the baseline. |
| `config` | object | yes | `{"path": str or null, "sha256": str}`. `sha256` is 64 lowercase hex: the hash of the config's canonical JSON (section 4). |
| `code` | str | yes | Commit, 7 to 40 lowercase hex. |
| `data` | str | yes | Dataset id and split, for example `aggrefact-dev:dev-B`. |
| `model` | str | yes | Model id as the result file names it. |
| `seeds` | list of int | yes | Not empty when present. |
| `budget` | str | yes | Compute and labels used, as the files state them. |
| `prereg` | str | yes | Repository path. |
| `holdout` | str | yes | Repository path of the holdout result. |
| `regression` | str | yes | Repository path of the regression result. |
| `result_files` | list of str | no | Repository paths of the committed files that record the result or the decision. May be empty. |
| `outcome` | enum | no | `promoted`, `rejected`, `inconclusive` or `not_run`. |
| `effect` | object | yes | `{"metric": str, "value": number}`. `metric` names the quantity, including "difference" when it is one. Finite. |
| `interval` | list of 2 numbers | yes | `[low, high]`, finite, `low <= high`. Needs `effect`. |
| `side_effects` | str | yes | Effects outside the primary metric. |
| `reason` | str | no | Why this outcome. Not empty. |
| `approver` | str | yes | The person who approved a promotion. |
| `next` | str | yes | What follows, or what would change the outcome. |

Repository paths are `prereg`, `holdout`, `regression` and each `result_files` entry. They are relative, use `/`, contain no `..`, and must exist under the repository root when the file is validated. An unsafe path gives one message and is not looked up. `config.path` is not a repository path: it names the config file for a reader, is not checked for existence, and CI configs are not committed.

`SUBSYSTEMS`, in this order: `calibration`, `retrieval`, `alignment`, `decomposition`, `checker`, `abstention`, `recipe`, `drift`, `redaction`, `repair`, `labels`. The first five are exactly the serde names of `lumen_stats::memory::Target` (`crates/lumen-stats/src/memory.rs`), so a product count and an experiment row can share a key. A test keeps them equal.

### Outcome rules

| Outcome | Meaning | Rules |
| --- | --- | --- |
| `promoted` | Evaluated, passed, and switched on or shipped. | G1 to G4 below. |
| `rejected` | Evaluated, and not promoted, whether the bar failed or a later decision refused it. | `result_files` not empty. |
| `inconclusive` | Ran, but the result cannot decide: a tie by construction, no measurement, a killed job. A valid end state. | Cites a file. |
| `not_run` | Planned, never started. Also the outcome of every draft row `check` prints. | `effect` and `interval` null. |

Every row except a `not_run` row cites a file: at least one of `prereg` or `result_files` is set. A `not_run` draft has nothing to cite yet.

### Promotion guards

- **G1.** `prereg`, `holdout` and `regression` are set and exist.
- **G2.** `approver` is set, not empty, and does not match `\b(claude|bot|ci|github-actions|automated|dependabot)\b` (case-insensitive). The approver is a named person.
- **G3.** The commit that adds a `promoted` row changes no evaluation file. Evaluation files are the paths that match `EVALUATION_GLOBS` and the row's own `prereg`, `holdout`, `regression` and `result_files`. `benchmarks/experiments.jsonl` itself is exempt.
- **G4.** The `prereg` file's first commit is an ancestor of, or the same commit as, the first commit of `holdout`, and is not the same commit. The preregistration precedes the run.

`EVALUATION_GLOBS`: `docs/prereg/**`, `benchmarks/**`, `python/lumen_lab/capeval/**`, `python/lumen_lab/learnsim/**`, `python/lumen_lab/recipe/**`, `python/lumen_lab/pii/**`, `python/lumen_lab/aggrefact.py`, `python/lumen_lab/gate.py`, `python/lumen_lab/stats.py`, `python/lumen_lab/experiments.py`.

G1 and G2 are row checks (`validate`). G3 and G4 need git (`verify-commits`).

## 3. Module API, `python/lumen_lab/experiments.py`

No code comments (Lumen rule). `mypy --strict` clean, ruff clean.

```python
OUTCOMES: tuple[str, ...]           # ("promoted", "rejected", "inconclusive", "not_run")
SUBSYSTEMS: tuple[str, ...]         # section 2 order
ROUTED: tuple[str, ...]             # SUBSYSTEMS[:5]
FIELDS: tuple[str, ...]             # section 2 order
EVALUATION_GLOBS: tuple[str, ...]
DEFAULT_FILE: Path                  # ROOT / "benchmarks" / "experiments.jsonl"

class ExperimentError(ValueError):
    line: int | None                # 1-based line in the file, None when not from a file
    field: str | None

@dataclass(frozen=True)
class Fingerprint:
    sha256: str
    data: str
    model: str

def parse_row(text: str, line: int | None = None) -> dict[str, Any]
def load(path: Path) -> list[dict[str, Any]]
def validate(rows: Sequence[dict[str, Any]], root: Path) -> list[str]
def check_append_only(old: str, new: str) -> None
def fingerprint(config: Path) -> Fingerprint
def find_repeat(rows: Sequence[dict[str, Any]], subsystem: str, fp: Fingerprint) -> dict[str, Any] | None
def near_repeats(rows: Sequence[dict[str, Any]], subsystem: str, fp: Fingerprint) -> list[dict[str, Any]]
def draft_row(rows: Sequence[dict[str, Any]], subsystem: str, fp: Fingerprint, config_path: str, code: str | None, date: str) -> dict[str, Any]
def verify_commits(root: Path, base: str, head: str = "HEAD") -> list[str]
def main(argv: Sequence[str] | None = None) -> int
```

- `parse_row` raises `ExperimentError` for bad JSON, missing or extra keys, a wrong type, a bad enum, a bad id, date, hash or commit, an overlong or multi-line string, an empty `reason`, `interval` without `effect`, and the outcome rules that need no files (`rejected` with no `result_files`; `not_run` with `effect` or `interval`; a row other than `not_run` with no citation). JSON `NaN` and `Infinity` are refused.
- `load` parses every line and raises on a duplicate or non-ascending `id`. An empty file is valid and loads as `[]`. A missing file raises `ExperimentError`.
- `validate` returns one message per problem, each starting `E0001:` (the row id): paths that do not exist under `root`, unsafe paths (one message each, with no existence check), G1 and G2. Empty list means valid.
- `check_append_only` raises `ExperimentError` unless `old` is a prefix of `new`, line by line, and `new` ends with `\n` when not empty.
- `fingerprint` reads a JSON object (not YAML) with string keys `data` and `model`. `sha256` is SHA-256 of `json.dumps(obj, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode("utf-8")`. Key order and whitespace do not change it. A missing file, bad JSON, a non-object or a missing or non-string `data` or `model` raises `ExperimentError`.
- `find_repeat` returns the last row with `outcome == "rejected"`, the same `subsystem`, `config.sha256 == fp.sha256`, `data == fp.data` and `model == fp.model`, else `None`.
- `near_repeats` returns the rows that are not a repeat but share `subsystem`, `data` and `model`, where `config` is null or the outcome is not `rejected`. They warn; they never block.
- `draft_row` returns a row that passes `parse_row`: next free id, `outcome` `not_run`, `config` `{"path": config_path, "sha256": fp.sha256}`, `data`, `model`, `code`, `date` filled, `result_files` `[]`, `reason` `"drafted by lumen-lab experiments check"`, every other nullable field null.
- `verify_commits` walks `git rev-list --reverse --no-merges base..head`. For each commit that touches `benchmarks/experiments.jsonl` it checks append-only against its first parent, parses the new rows, and applies G3 and G4 to each new `promoted` row. G3 reads the commit's own changes (`git diff-tree --no-commit-id --name-only -r <commit>`). G4 takes a file's first commit from `git log --reverse --format=%H <head> -- <path>` and compares with `git merge-base --is-ancestor`. Merge commits are skipped because their diff against the first parent holds every change of the branch, which would turn a result file added in an earlier commit into a G3 error. To keep merges from hiding an edit, it then checks append-only once more between the file at `base` and at `head` (an absent file counts as empty), with a message that starts with the first 7 characters of `head`. A merge commit that itself adds a `promoted` row, one that no parent holds, is refused, because G3 and G4 are read from ordinary commits only. It returns messages that start with the first 7 characters of the commit hash. A row edited, removed or reordered is one message for that commit.

## 4. CLI contract

`lumen-lab experiments` is a nested subcommand in `python/lumen_lab/cli.py` (the `gold` subparser at line 3352 is the pattern). Its handlers call `experiments.main` with the arguments after `experiments`, and exit with its return value. `main` never raises `SystemExit`: an argparse usage error returns 2.

### `lumen-lab experiments validate [--file F] [--root R]`

Loads and validates. Exit 0 when valid, printing `valid: N rows`. Exit 1 when invalid, printing each message to stderr. Exit 2 for a usage error or an unreadable file.

### `lumen-lab experiments check --subsystem X --config FILE [--file F] [--root R] [--code SHA] [--date YYYY-MM-DD] [--out PATH] [--rerun-of ID --prereg PATH]`

"Same experiment" means the same `subsystem`, the same config hash, and the same `data` and `model` as read from the config. Code is not part of it: rerunning a rejected config on new code is still a repeat, and needs `--rerun-of`.

| Case | Exit | stdout | stderr |
| --- | --- | --- | --- |
| No rejected repeat | 0 | the draft row, one JSON line | one `possible repeat: <id> (<outcome>)` line per near repeat |
| Rejected repeat, no `--rerun-of` | 1 | nothing | `blocked: <id> rejected the same subsystem, config, data and model`, then that row as one JSON line |
| Rejected repeat, `--rerun-of` names it and `--prereg` passes the rerun rule | 0 | the draft row, with `prereg` set and `change` `"rerun of <id>"` | `rerun of <id> allowed by <prereg>` |
| `--rerun-of` given but it fails the rerun rule | 1 | nothing | why |
| Bad arguments, unreadable config or log, invalid log, unknown subsystem | 2 | nothing | why |

Rerun rule: `--rerun-of` is the id of the repeat `find_repeat` returns; `--prereg` is a repository path (section 2 rules) relative to `--root`, tracked by git there (`git -C <root> ls-files --error-unmatch -- <path>`), different from that row's `prereg`, and the text of `<root>/<path>` contains the id.

`--root` defaults to the repository root (`DEFAULT_FILE.parents[1]`) and `--file` to `<root>/benchmarks/experiments.jsonl`. The draft's `config.path` is the `--config` path relative to `--root`, with `/`, when the file is inside `--root`, and its file name otherwise (a CI config in `$RUNNER_TEMP` becomes `experiment.json`). `--code` defaults to `git -C <root> rev-parse HEAD` (null when git fails); `--date` defaults to today in UTC. `--out` also writes the printed row and a final `\n` to PATH. `check` never writes `benchmarks/experiments.jsonl`.

### `lumen-lab experiments verify-commits --base REV [--head REV] [--root R]`

Exit 0 when `verify_commits` returns nothing, exit 1 with the messages on stderr otherwise, exit 2 on a git error.

## 5. Scored workflows that call `check`

A workflow is scored when a dispatch of it produces a result that a preregistration judges, or a result file that is committed under `benchmarks/results/` or `benchmarks/aggrefact/`. Each such workflow gets, in each scored job, before the scored step:

```yaml
- name: Experiment memory
  env:
    RERUN_OF: ${{ inputs.rerun_of }}
    RERUN_PREREG: ${{ inputs.rerun_prereg }}
  run: |
    rerun=()
    if [ -n "$RERUN_OF" ]; then rerun=(--rerun-of "$RERUN_OF" --prereg "$RERUN_PREREG"); fi
    uv run lumen-lab experiments check --subsystem <X> --config "$RUNNER_TEMP/experiment.json" \
      --code "${{ github.sha }}" --out "$RUNNER_TEMP/experiment-row.json" "${rerun[@]}"
    cat "$RUNNER_TEMP/experiment-row.json" >> "$GITHUB_STEP_SUMMARY"
```

Inputs reach the shell through `env`, never through `${{ }}` inside `run`, so a dispatch input cannot inject a command.

The step before it writes `experiment.json` from the workflow's inputs, plus `data` and `model`. The row is uploaded as the artifact `experiment-row`. Optional inputs `rerun_of` and `rerun_prereg` are added to `workflow_dispatch`. Smoke runs on pull requests do not call it.

| Workflow | Scored jobs | `--subsystem` |
| --- | --- | --- |
| `capeval-linux.yml` | every job of a `workflow_dispatch` scored run | per job: `labels`, `calibration`, `drift`, `recipe`, `checker` (adapter jobs), `retrieval` (memory job) |
| `learnsim-linux.yml` | dispatched hypothesis jobs | `checker` for S7, `calibration` for S5, `retrieval` for L2 |
| `recipe-linux.yml` | `h8` | `recipe` |
| `aggrefact.yml` | dispatched dev runs | `checker` |
| `verify-accuracy.yml` | dispatched runs | `checker` |
| `verify-speed.yml` | dispatched runs (the swaps and human-adjudicated floors and the speed bars that several preregistrations read) | `checker` |
| `machine-checks.yml` | the `backend-exports` job (a scored read of the registered bake-off sample) | `checker` |
| `release-risk.yml` | dispatched runs | `checker` |
| `adapter-linux.yml` | dispatched timing runs | `checker` |
| `pii-linux.yml` (PR #91) | dispatched runs: `lumen`, `rival` and `score` | `redaction` |
| `drift-recipe.yml` (PR #93) | dispatched `suite` runs | `drift` and `recipe`, one `check` call each |
| `trainmcp` `submit` (not a workflow) | scored kernels | `checker`. `submit` takes an optional `experiment` argument, `{"subsystem", "config", "rerun_of", "prereg"}`, and before taking the run lock applies the same repeat and rerun rules, raising `ValueError` that starts `blocked: <id>`. PR 7.4 adds `test_submit_refuses_a_rejected_repeat` and `test_submit_allows_a_rerun_with_an_addendum` beside the existing trainmcp tests. |

Every other workflow is exempt, each with its reason in `EXEMPT_WORKFLOWS` of the test file, which is the list of record: `ci.yml` and `eval-gate.yml` (tests and the merge gate, not experiments); `capeval-memory.yml`, `load.yml` and `tiers-linux.yml` (measurements that no preregistration judges); `btm-b1.yml`, `btm-b2-data.yml`, `btm-b3-data.yml` and `btm-resume.yml` (data preparation, latency and resumed training; the scored kernels they feed go through `trainmcp submit`); and the sign-off, docs, image, integration and release workflows. The PR 7.4 test fails when a workflow is in neither list.

`pii-linux.yml` (open PR #91) and `drift-recipe.yml` (open PR #93) are listed in `SCORED_WORKFLOWS` of the test file already. The PR 7.4 test checks each listed workflow that is present, and fails for a present workflow in neither list. So PR 7.4 adds the step to whichever of the two is on `main` when it is built, and the other PR adds it when it rebases after PR 7.4. No test list needs an edit.

## 6. `lumen learn failures`

Read-only report on one deployment's data. It proposes nothing and changes nothing.

- **Store.** `Store::open_read_only(path)` in `crates/lumen-store/src/meta.rs`: `OpenFlags::SQLITE_OPEN_READ_ONLY`, no migrations, no `journal_mode` pragma. A database whose schema is older than the binary's is an input error (exit 2) that says to run `lumen serve` once.
- **Query.** `Store::failure_counts(collection: Option<&str>) -> Result<FailureCounts>` in `crates/lumen-store/src/memory.rs`, beside `routed_counts`. The disagreement part reuses the routing loop of `routed_counts`: the loop moves into a private `routed_counts_in(collection: Option<&str>)` that filters trusted claims by `collection_id`, and `routed_counts()` becomes `routed_counts_in(None)`, so its output and tests do not change.
- **Output** (JSON, integers only, every key always present):

```json
{
  "disagreements": 0,
  "routed": {"calibration": 0, "retrieval": 0, "alignment": 0, "decomposition": 0, "checker": 0},
  "rejected_claims": {"total": 0, "label_agrees": 0, "label_disagrees": 0, "unlabelled": 0},
  "abstentions": {"total": 0, "weak_retrieval": 0, "unsupported_answer": 0, "no_evidence": 0, "unmentioned_term": 0, "off_topic": 0, "missing_slot": 0}
}
```

- `routed` counts a disagreement once for each target `route` returns, so it can sum to more than `disagreements`.
- A rejected claim is a claim whose `verdict` is not `"supported"`. Its trusted label either agrees, disagrees (it is then also among the disagreements), or is missing.
- Abstentions are traces with `abstained` true, counted by `AbstainReason::name`. The keys come from that enum, so a new reason adds a key. A trace that abstained with no reason counts in `total` only.
- `--collection ID` limits every count to one collection.
- No text: no claim, query, evidence, collection name or id appears in the output.
- Help text ends `Exit codes: 0 done, 2 input error.`, like the other `learn` commands.

## 7. Build split

Each PR branches from the latest `origin/main`, removes the `xfail` markers of its own tests and nothing else, and lists deviations in its body.

| PR | Content | Depends on | Acceptance tests |
| --- | --- | --- | --- |
| **7.1** | `experiments.py` (all of section 3 except `verify_commits`), `validate` and `check`, an empty `benchmarks/experiments.jsonl`, and a `lumen-lab experiments validate` step in the Python job of `ci.yml` | none | `test_experiments_stage7.py` tests marked `PR71` |
| **7.2** | `verify_commits` and its CLI, and a CI step that runs `lumen-lab experiments verify-commits --base origin/main` on pull requests that touch `benchmarks/experiments.jsonl` (checkout with `fetch-depth: 0`) | 7.1 | `PR72` |
| **7.3** | The backfill rows of section 8, in that order, ids `E0001` upward | 7.1 | `PR73` |
| **7.4** | The `check` step in every workflow of section 5, `trainmcp submit` refusing repeats, and `EXEMPT_WORKFLOWS` kept complete | 7.1; after 7.3 so the checks have rows | `PR74` |
| **7.5** | `Store::open_read_only`, `Store::failure_counts`, `lumen learn failures` | none | Rust tests below |

PR 7.5 Rust tests, in `crates/lumen-store/src/memory.rs` tests and `crates/lumen-cli/tests/learn_cli.rs`:

- `failure_counts_match_routed_counts_for_disagreements`: a store with one disagreement per routing-table row; `routed` equals `routed_counts()` field by field.
- `failure_counts_split_rejected_claims_by_label`: four rejected claims (agreeing label, disagreeing label, no label, no label) give 1, 1, 2.
- `failure_counts_count_abstentions_by_reason`: one trace per `AbstainReason`, one abstained trace with no reason, one answered trace; totals 7 and 1 per reason.
- `failure_counts_respect_the_collection_filter`.
- `learn_failures_prints_no_text`: claim texts, queries and collection names carry a marker string; stdout does not contain it, and every leaf value of the JSON is an integer.
- `learn_failures_leaves_the_database_unchanged`: SHA-256 of the database file, and of `-wal` and `-shm` when present, are equal before and after; it also succeeds when the database file is read-only on disk.
- `learn_failures_rejects_an_old_schema`: exit 2.

Build order: 7.1 and 7.5 in parallel; then 7.2 and 7.3 in parallel; then 7.4. 7.1 to 7.4 are Sonnet builds (the targets file, section 6); 7.5 is also Sonnet, with the read-only open reviewed by Opus.

## 8. Backfill rows

Rows only; PR 7.3 writes them. A value not given here and not stated in a cited file is `null`. The builder copies a value only from the files the row cites, and leaves it `null` when the files do not state it. `date` follows the rule of section 2. `config` is `null` for every backfill row: no config file of these runs exists in the form of section 4.

| # | Subsystem | Experiment | Outcome | Prereg | Result files | Values stated in the files |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | checker | Grounding stage 1: the unsupported-side absence rule | rejected | null | `benchmarks/results/aggrefact-2026-12-08-stage1-absence.md`, `.json` | run 47964443501; dev-B: decides 14.6% of claims at 75.3% accuracy |
| 2 | checker | Grounding stage 2: set cover | rejected | null | `benchmarks/results/aggrefact-2026-12-08-stage2-cover.md`, `.json`, `aggrefact-2026-12-08-stage2-swaps.json` | run 47967179576; failed: swaps |
| 3 | checker | Grounding stage 3: atoms | rejected | null | `benchmarks/results/aggrefact-2026-12-08-stage3-atoms.md`, `.json`, `aggrefact-2026-12-08-stage3-swaps.json` | run 48030549330, harness `d0349249c3dd3ffb9dc3a844e4ac590fd898a97e`, 9585 claims; failed: M57 keep rule, gain, admission |
| 4 | checker | Grounding stage 5: four-signal combiner | rejected | `docs/prereg/2026-12-08-grounding-s5-combiner.md` | `benchmarks/results/aggrefact-2026-12-08-stage5-combiner.md`, `.json` | run 48052178300, 9585 claims; BAcc 68.20 to 69.58, gain +1.37; worst subset -2.76, allowed -2 |
| 5 | checker | Grounding stage 5: redesigned combiner (override) | rejected | `docs/prereg/2026-12-08-grounding-s5-combiner.md` | `benchmarks/results/aggrefact-2026-12-08-stage5-override.md`, `.json`, `docs/adr/0020-grounding-combiner-not-shipped.md` | run 48052178300; passed its keep rule on dev; not shipped (ADR 0020: the product cannot compute `novel_mass`) |
| 6 | abstention | Grounding stage 6: certified abstention | rejected | `docs/prereg/2026-12-08-grounding-s6-abstention.md` | `benchmarks/results/aggrefact-2026-12-08-stage6-dev.md`, `.json`, `aggrefact-2026-12-08-stage6-test.md`, `.json` | test run 48057061785; strata kept: none; coverage 4.7% |
| 7 | checker | Grounding stage 7: abstain band to the opt-in judge | not_run | `docs/prereg/2026-12-08-grounding-s7-cascade.md` | none | not measured: no `JUDGE_API_KEY` secret |
| 8 | checker | Grounding stage 8: fine-tune, variant B | rejected | `docs/prereg/2026-12-10-grounding-s8-variant-b.md` | `benchmarks/results/aggrefact-2026-12-14-s8-variant-b.md`, `.json`, `aggrefact-2026-12-14-s8-variant-b-ablation.md` | neither model kept; stage 8 closed |
| 9 | checker | Product combiner | rejected | `docs/prereg/2026-12-09-ship-combiner.md` | `benchmarks/results/aggrefact-2026-12-13-product-combiner.md`, `.json` | BAcc 68.20 to 70.13, gain +1.93 (needed +0.5); worst subset -2.71, allowed -2 |
| 10 | checker | Product combiner, redesign | rejected | `docs/prereg/2026-12-13-ship-combiner-redesign.md` | `benchmarks/results/aggrefact-2026-12-13-product-combiner-redesign.md`, `.json` | gain +0.39 (needed +0.5); worst subset -0.67 |
| 11 | checker | P-B7 combiner refit, margin 0.35 | rejected | `docs/prereg/2026-12-13-beat-the-market.md` | `benchmarks/results/btm-b3-combiner-refit.md`, `.json` | gain 0.22 (needs 0.50); worst subset -1.25; floors not measured |
| 12 | checker | learn-sim S7 H2: adapter arm against the cut arm | rejected | `docs/prereg/2026-12-15-learn-sim.md` | `benchmarks/results/learnsim/linux-s7.json`, `benchmarks/results/learnsim/README.md` | run 49890512010, code `7fe9912`, seeds 0 to 4; effect: `l1+l3` minus `l1-base` BAcc difference -2.62; `next`: suspected weakened 180-word input (assessment section 4), Stage 7b |
| 13 | checker | learn-sim S7 H3: labels to reach the target | rejected | `docs/prereg/2026-12-15-learn-sim.md` | same as 12 | target 59.79; active+audit never reaches it, random at 250 |
| 14 | checker | learn-sim S7 H5: release risk at the 0.05 cap | rejected | `docs/prereg/2026-12-15-learn-sim.md` | same as 12 | 54 of 55 collection-seeds above 0.05 (largest 0.87); shipped verdicts 43 of 55 |
| 15 | recipe | H8 on the L1 learner | rejected | `docs/prereg/2026-12-16-recipe-h8.md` | `benchmarks/results/recipe/linux-h8.json`, `linux-recipe.json`, `headroom.json`, `README.md` | rerun 49906284941 at `4b66eb4` (first run 49893148347); labels saved mean 0.0, interval [0.0, 0.0], 55 cells; root cause: the L1 learner has no headroom on the dev shards |
| 16 | recipe | H8 on the adapter learner | not_run, unless a committed result exists | `docs/prereg/2026-12-17-recipe-h8-l3.md` | none found at `3c6963d` | the builder searches `benchmarks/results/` for a result of this prereg; if one exists, the row takes its outcome and this design is corrected in the PR body |
| 17 | calibration | Capability run H-C | inconclusive | `docs/prereg/2026-12-16-capability-eval.md` | `docs/prereg/2026-12-20-capability-eval-addendum-3.md`, `docs/audit/2026-12-20-next-level-assessment.md`, `docs/prereg/2026-12-17-capability-eval-addendum-2.md` | run 50022315527 at `92ca6f5` (the commit is stated in addendum 2); both arms equal on every unit (B2) |
| 18 | drift | Capability run H-D | inconclusive | `docs/prereg/2026-12-16-capability-eval.md` | `docs/prereg/2026-12-17-capability-eval-addendum-2.md`, `docs/audit/2026-12-20-next-level-assessment.md` | run 50022315527; both medians "never"; Lumen 0 of 15 alarms, Page-Hinkley 2 of 15 (B3) |
| 19 | recipe | Capability run H-I | inconclusive | `docs/prereg/2026-12-16-capability-eval.md` | same as 18 | run 50022315527; the start recipe already meets its target (B4) |
| 20 | labels | Capability run H-B, `compare (labels)` | inconclusive | `docs/prereg/2026-12-16-capability-eval.md` | `docs/prereg/2026-12-17-capability-eval-addendum-2.md` | run 50022315527; cancelled at its 30-minute timeout, no output |
| 21 | retrieval | Capability run H-E, `compare (memory)` | inconclusive | `docs/prereg/2026-12-16-capability-eval.md` | `docs/prereg/2026-12-17-capability-eval-addendum-2.md` | run 50022315527; cancelled at its 60-minute timeout, no output |
| 22 | checker | Capability run H-G and H-J, `compare (adapter)` | inconclusive | `docs/prereg/2026-12-16-capability-eval.md` | `docs/prereg/2026-12-17-capability-eval-addendum-2.md`, `docs/prereg/2026-12-20-capability-eval-addendum-4.md` | run 50022315527; step failed with exit 143 about a minute before its limit (addendum 4, D4) |
| 23 | checker | Capability run, `hhem` and `setfit` rival shards | inconclusive | `docs/prereg/2026-12-16-capability-eval.md` | `docs/prereg/2026-12-20-capability-eval-addendum-4.md` | run 50629629329; exit 143 in the rival stage, 0 items done |
| 24 | checker | C2: score the teacher once on dev-B | rejected | `docs/prereg/2026-12-13-beat-the-market.md` | `benchmarks/results/btm-b2-runs.md`, `btm-c2-teacher.json`, `btm-c2-protocol.md` | dev-B BAcc 70.26 (bar 74.0), AUROC 0.7382 (bar 0.812); supported cut 0.633825 fitted on dev-A; floors not run |
| 25 | checker | C2 miss audit: is a second data round allowed? | rejected | `docs/prereg/2026-12-13-beat-the-market.md` | `benchmarks/results/btm-c2-audit.md`, `btm-c2-audit.json`, `btm-c2-audit-protocol.md` | largest family `paraphrase` 19 of 100, needs 40; `next`: track goes to the owner |

Row 25's hypothesis is the prereg's B4 condition: "at least 40% of the 100 sampled errors in one family" (`docs/prereg/2026-12-13-beat-the-market.md`, line 58).

Not backfilled, with the reason. The reviewer or the owner may add them later as dated rows.

| Experiment | File | Why not |
| --- | --- | --- |
| Grounding stage 2, gated cover | `benchmarks/results/aggrefact-2026-12-08-stage2-gated.md` ("Go: port to Rust") | Passed. A `promoted` row needs G1 and G2, and no named approver, holdout or regression file is recorded. Any other outcome would misstate the file. |
| Cascade calibration, T5 | `benchmarks/cascade/report.md` (T5 met), `docs/prereg/2026-11-29-cascade-calibration.md` | Same: passed, shipped opt-in, no approver recorded. |
| Grounding stage 4, typed guards | `benchmarks/results/aggrefact-2026-12-08-stage4-ablation.md` | The committed file states no verdict. |
| learn-sim V2, V5, H1, H6, H7 and the S5 and S6 hypotheses | `benchmarks/results/learnsim/README.md` | Outside the plan's backfill list. They belong in Stage 7b, which retests H1, H3, H6, H7 and H8. |

## 9. Acceptance tests

[`python/tests/test_experiments_stage7.py`](../../python/tests/test_experiments_stage7.py). Each test is marked `xfail(strict=True)` with the PR that builds it, so it fails as "xfail" until then and turns red if it passes while still marked. The PR removes the markers of its own tests and nothing else. A test may not be changed to pass; a wrong test is reported to the reviewer, who decides.

| Group | Covers |
| --- | --- |
| PR71 | schema and enums, subsystem names equal the Rust routing targets, id and date rules, no extra keys, string limits, outcome rules, G1, G2, inconclusive valid, append-only, fingerprint stable under key order, repeat found only for the same subsystem, config, data and model, near repeats warn, `check` exit codes 0, 1, 2 and the rerun rule, draft row valid, `check` never writes the log, `validate` on the committed file |
| PR72 | G3 (an evaluation file changed with a promotion), G4 (prereg after holdout), append-only across commits, a clean promotion passes |
| PR73 | every row of section 8 is present with its subsystem, outcome and cited files, and no promoted row exists |
| PR74 | every present workflow is in exactly one of `SCORED_WORKFLOWS` and `EXEMPT_WORKFLOWS`, and each present scored workflow calls `check` with `--out` and takes `rerun_of` |

### Review checklist (from "Review after each stage")

- [ ] Every item of the stage is present, or its absence is stated.
- [ ] No threshold, gate, margin, metric or frozen set changed outside the plan.
- [ ] The preregistration commit precedes the run commit.
- [ ] Each new test fails when its change is reverted (spot-check at least two).
- [ ] With the feature off, output is unchanged.
- [ ] Refusal, isolation, `no_llm`, injection and data handling are no weaker.
- [ ] Every number in the docs matches its file, recomputed for the headline.
- [ ] No personal data, dataset text, weights or secrets in the diff.
- [ ] Failure paths: timeout, missing model, empty input, Unicode, cancellation.
- [ ] CI is green on the exact commit under review.

Stage 7 specifics for the same review:

- [ ] Each backfill value appears in the file its row cites; every other value is null.
- [ ] `lumen learn failures` opens the database read-only and its output holds integers only.
- [ ] No acceptance test was edited other than to remove its own marker.
- [ ] "With the feature off": `check` adds a step and never changes a scored step's inputs or outputs.

## 10. Expert input (P6, P9) and Stage 7b

`C:\Users\Admin\Desktop\sol\nine-problems-calculations.ipynb`, cells 33 and 36, were read as unverified ideas. Nothing in Stages 7.1 to 7.5 depends on them, and no number from them is a Lumen claim.

- **P6, a failed test is weak evidence when power is low.** The notebook computes the likelihood ratio against an effect after a fail as 0.95 / (1 - power): 1.06 at power 0.1, 1.9 at 0.5, 4.75 at 0.8. If that holds, a `rejected` row from an underpowered run says little, and blocking its repeat forever is too strong. Idea for 7b: add the preregistered power to the row and let `check` warn, not block, on a rejection below 0.8 power. Stage 7 keeps the plan's rule: every `rejected` row blocks.
- **P6, retests across the log.** The notebook finds that with 9 independent tests at 0.05, P(at least 2 pass by chance) is 0.071, and gives paired sample sizes at a Holm level of 0.05/7. Idea for 7b: count prior rows of the same subsystem in this log and set the retest's alpha from that count.
- **P9, promotion by betting on audited discordant pairs, and a Shiryaev-Roberts drift trigger.** Simulated there with synthetic error rates. Idea for 7b: the promotion guard G4 could require such a test's result file as `holdout`.
- **P9, feedback bias.** In the notebook's synthetic world, raw user feedback overstates the error rate by about +0.30, while the audit mean and an audit-plus-model estimate are unbiased. This supports section 6: `lumen learn failures` reports counts, not rates, and makes no claim about error rates.

**Where Stage 7b uses this memory.** Stage 7b (finish self-learning) retests H2 and H5 on full inputs, takes PR #78, hardware tiers PR2 and PR3, C15 trigger robustness, and gives the failed H1, H3, H6, H7 and H8 a root cause and one preregistered retest or a recorded loss. Each of those retests:

1. runs `lumen-lab experiments check` before its scored run; the H2, H3, H5 and H8 retests hit rows 12 to 15 and so need `--rerun-of` with a dated addendum that names the row;
2. adds its own row in the PR that commits its result, with `inconclusive` allowed;
3. checks C3 to C7 the same way: C3 starts only through a rerun rule over rows 24 and 25, which records the owner's decision.
