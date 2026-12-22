import argparse
import hashlib
import json
import math
import re
import subprocess
import sys
from collections.abc import Sequence
from dataclasses import dataclass
from datetime import UTC, date, datetime
from pathlib import Path, PurePosixPath
from typing import Any, NoReturn

from lumen_lab.paths import ROOT

OUTCOMES: tuple[str, ...] = ("promoted", "rejected", "inconclusive", "not_run")
SUBSYSTEMS: tuple[str, ...] = (
    "calibration",
    "retrieval",
    "alignment",
    "decomposition",
    "checker",
    "abstention",
    "recipe",
    "drift",
    "redaction",
    "repair",
    "labels",
)
ROUTED: tuple[str, ...] = SUBSYSTEMS[:5]
FIELDS: tuple[str, ...] = (
    "id",
    "date",
    "subsystem",
    "failure",
    "root_cause",
    "hypothesis",
    "expected",
    "change",
    "config",
    "code",
    "data",
    "model",
    "seeds",
    "budget",
    "prereg",
    "holdout",
    "regression",
    "result_files",
    "outcome",
    "effect",
    "interval",
    "side_effects",
    "reason",
    "approver",
    "next",
)
EVALUATION_GLOBS: tuple[str, ...] = (
    "docs/prereg/**",
    "benchmarks/**",
    "python/lumen_lab/capeval/**",
    "python/lumen_lab/learnsim/**",
    "python/lumen_lab/recipe/**",
    "python/lumen_lab/pii/**",
    "python/lumen_lab/aggrefact.py",
    "python/lumen_lab/gate.py",
    "python/lumen_lab/stats.py",
    "python/lumen_lab/experiments.py",
)
DEFAULT_FILE: Path = ROOT / "benchmarks" / "experiments.jsonl"

_MAX_TEXT = 400
_OPTIONAL_TEXT = (
    "failure",
    "root_cause",
    "hypothesis",
    "expected",
    "change",
    "data",
    "model",
    "budget",
    "prereg",
    "holdout",
    "regression",
    "side_effects",
    "approver",
    "next",
)
_PATH_FIELDS = ("prereg", "holdout", "regression")
_NOT_A_PERSON = re.compile(r"\b(claude|bot|ci|github-actions|automated|dependabot)\b", re.IGNORECASE)
_DRAFT_REASON = "drafted by lumen-lab experiments check"


class ExperimentError(ValueError):
    def __init__(self, message: str, line: int | None = None, field: str | None = None) -> None:
        super().__init__(message if line is None else f"line {line}: {message}")
        self.line = line
        self.field = field


@dataclass(frozen=True)
class Fingerprint:
    sha256: str
    data: str
    model: str


def _refuse_constant(name: str) -> NoReturn:
    raise ValueError(f"{name} is not allowed")


def _unique_keys(pairs: list[tuple[str, Any]]) -> dict[str, Any]:
    obj = dict(pairs)
    if len(obj) != len(pairs):
        raise ValueError("a key appears twice")
    return obj


def _json(text: str) -> Any:
    try:
        return json.loads(text, parse_constant=_refuse_constant, object_pairs_hook=_unique_keys)
    except RecursionError as e:
        raise ValueError("the JSON is nested too deeply") from e


def _text_problem(value: Any) -> str | None:
    if not isinstance(value, str):
        return "must be a string"
    if len(value) > _MAX_TEXT:
        return f"is longer than {_MAX_TEXT} characters"
    if value.splitlines() not in ([], [value]):
        return "must be a single line"
    try:
        value.encode("utf-8")
    except UnicodeEncodeError:
        return "is not valid Unicode"
    return None


def _is_number(value: Any) -> bool:
    if isinstance(value, bool) or not isinstance(value, int | float):
        return False
    try:
        return math.isfinite(value)
    except OverflowError:
        return False


def _check_row(row: dict[str, Any], line: int | None) -> None:
    def fail(field: str, message: str) -> NoReturn:
        raise ExperimentError(f"{field} {message}", line, field)

    def text(field: str, value: Any) -> None:
        problem = _text_problem(value)
        if problem:
            fail(field, problem)

    for field in ("id", "date", "subsystem", "outcome", "reason"):
        text(field, row[field])
    for field in _OPTIONAL_TEXT:
        if row[field] is not None:
            text(field, row[field])
    if not re.fullmatch(r"E[0-9]{4}", row["id"]):
        fail("id", "must be E followed by 4 digits")
    if not re.fullmatch(r"[0-9]{4}-[0-9]{2}-[0-9]{2}", row["date"]):
        fail("date", "must be YYYY-MM-DD")
    try:
        date.fromisoformat(row["date"])
    except ValueError:
        fail("date", "is not a real date")
    if row["subsystem"] not in SUBSYSTEMS:
        fail("subsystem", f"must be one of {', '.join(SUBSYSTEMS)}")
    if row["outcome"] not in OUTCOMES:
        fail("outcome", f"must be one of {', '.join(OUTCOMES)}")
    if not row["reason"].strip():
        fail("reason", "must not be empty")

    config = row["config"]
    if config is not None:
        if not isinstance(config, dict) or set(config) != {"path", "sha256"}:
            fail("config", "must be an object with path and sha256")
        if config["path"] is not None:
            text("config", config["path"])
        if not isinstance(config["sha256"], str) or not re.fullmatch(r"[0-9a-f]{64}", config["sha256"]):
            fail("config", "sha256 must be 64 lowercase hex characters")
    code = row["code"]
    if code is not None and (not isinstance(code, str) or not re.fullmatch(r"[0-9a-f]{7,40}", code)):
        fail("code", "must be 7 to 40 lowercase hex characters")
    seeds = row["seeds"]
    if seeds is not None and (not isinstance(seeds, list) or not seeds or any(type(s) is not int for s in seeds)):
        fail("seeds", "must be a non-empty list of integers")
    files = row["result_files"]
    if not isinstance(files, list):
        fail("result_files", "must be a list of strings")
    for path in files:
        text("result_files", path)
    effect = row["effect"]
    if effect is not None:
        if not isinstance(effect, dict) or set(effect) != {"metric", "value"}:
            fail("effect", "must be an object with metric and value")
        text("effect", effect["metric"])
        if not _is_number(effect["value"]):
            fail("effect", "value must be a finite number")
    interval = row["interval"]
    if interval is not None:
        if not isinstance(interval, list) or len(interval) != 2 or not all(_is_number(v) for v in interval):
            fail("interval", "must be a list of 2 finite numbers")
        if interval[0] > interval[1]:
            fail("interval", "low is above high")
        if effect is None:
            fail("interval", "needs effect")

    if row["outcome"] == "rejected" and not files:
        fail("result_files", "must not be empty for a rejected row")
    if row["outcome"] == "not_run":
        for field in ("effect", "interval"):
            if row[field] is not None:
                fail(field, "must be null for a not_run row")
    elif row["prereg"] is None and not files:
        fail("result_files", "or prereg must cite a file")


def parse_row(text: str, line: int | None = None) -> dict[str, Any]:
    try:
        row = _json(text)
    except ValueError as e:
        raise ExperimentError(f"bad JSON: {e}", line) from e
    if not isinstance(row, dict):
        raise ExperimentError("a row must be a JSON object", line)
    for field in FIELDS:
        if field not in row:
            raise ExperimentError(f"missing key {field}", line, field)
    for field in row:
        if field not in FIELDS:
            raise ExperimentError(f"unknown key {field[:40]!r}", line, field)
    if tuple(row) != FIELDS:
        raise ExperimentError("the keys are not in the schema order", line)
    _check_row(row, line)
    return row


def _read(path: Path) -> str:
    return path.read_text(encoding="utf-8")


def _parse_log(text: str) -> list[dict[str, Any]]:
    if not text:
        return []
    lines = text.split("\n")
    if lines.pop() != "":
        raise ExperimentError("the last line does not end with a newline", len(lines) + 1)
    rows: list[dict[str, Any]] = []
    for number, content in enumerate(lines, 1):
        if not content.strip():
            raise ExperimentError("blank line", number)
        row = parse_row(content, number)
        if rows and row["id"] <= rows[-1]["id"]:
            raise ExperimentError(f"id {row['id']} does not ascend after {rows[-1]['id']}", number, "id")
        rows.append(row)
    return rows


def load(path: Path) -> list[dict[str, Any]]:
    try:
        text = _read(path)
    except (OSError, UnicodeDecodeError) as e:
        raise ExperimentError(f"cannot read {path}: {e}") from e
    return _parse_log(text)


def _unsafe(path: str) -> bool:
    if not path or "\\" in path or path.startswith("/") or re.match(r"[A-Za-z]:", path):
        return True
    return ".." in path.split("/")


def validate(rows: Sequence[dict[str, Any]], root: Path) -> list[str]:
    messages: list[str] = []
    for row in rows:
        cited = [(field, row[field]) for field in _PATH_FIELDS if row[field] is not None]
        cited += [("result_files", path) for path in row["result_files"]]
        for field, path in cited:
            if _unsafe(path):
                messages.append(f"{row['id']}: {field} is not a safe repository path: {path}")
            elif not (root / path).is_file():
                messages.append(f"{row['id']}: {field} does not exist: {path}")
        if row["outcome"] != "promoted":
            continue
        for field in _PATH_FIELDS:
            if row[field] is None:
                messages.append(f"{row['id']}: a promoted row needs {field}")
        approver = row["approver"]
        if approver is None or not approver.strip() or _NOT_A_PERSON.search(approver):
            messages.append(f"{row['id']}: a promoted row needs a named person as approver")
    return messages


def check_append_only(old: str, new: str) -> None:
    if new and not new.endswith("\n"):
        raise ExperimentError("the file does not end with a newline")
    before = old.removesuffix("\n").split("\n") if old else []
    after = new.removesuffix("\n").split("\n") if new else []
    for number, content in enumerate(before, 1):
        if number > len(after) or after[number - 1] != content:
            raise ExperimentError("an existing row was edited, removed or reordered", number)


def fingerprint(config: Path) -> Fingerprint:
    try:
        obj = _json(_read(config))
        if not isinstance(obj, dict):
            raise ExperimentError(f"config {config} must be a JSON object")
        for key in ("data", "model"):
            problem = _text_problem(obj.get(key))
            if problem:
                raise ExperimentError(f"config {config}: {key} {problem}", field=key)
        canonical = json.dumps(obj, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode("utf-8")
    except ExperimentError:
        raise
    except (OSError, ValueError) as e:
        raise ExperimentError(f"cannot read config {config}: {e}") from e
    return Fingerprint(sha256=hashlib.sha256(canonical).hexdigest(), data=obj["data"], model=obj["model"])


def _same_target(row: dict[str, Any], subsystem: str, fp: Fingerprint) -> bool:
    return (row["subsystem"], row["data"], row["model"]) == (subsystem, fp.data, fp.model)


def find_repeat(rows: Sequence[dict[str, Any]], subsystem: str, fp: Fingerprint) -> dict[str, Any] | None:
    repeats = [
        row
        for row in rows
        if row["outcome"] == "rejected"
        and row["config"] is not None
        and row["config"]["sha256"] == fp.sha256
        and _same_target(row, subsystem, fp)
    ]
    return repeats[-1] if repeats else None


def near_repeats(rows: Sequence[dict[str, Any]], subsystem: str, fp: Fingerprint) -> list[dict[str, Any]]:
    return [
        row
        for row in rows
        if _same_target(row, subsystem, fp) and (row["config"] is None or row["outcome"] != "rejected")
    ]


def draft_row(
    rows: Sequence[dict[str, Any]],
    subsystem: str,
    fp: Fingerprint,
    config_path: str,
    code: str | None,
    date: str,
) -> dict[str, Any]:
    number = max((int(row["id"][1:]) for row in rows), default=0) + 1
    row: dict[str, Any] = dict.fromkeys(FIELDS)
    row.update(
        id=f"E{number:04d}",
        date=date,
        subsystem=subsystem,
        config={"path": config_path, "sha256": fp.sha256},
        code=code,
        data=fp.data,
        model=fp.model,
        result_files=[],
        outcome="not_run",
        reason=_DRAFT_REASON,
    )
    _check_row(row, None)
    return row


def _git(root: Path, *args: str) -> str | None:
    try:
        done = subprocess.run(["git", "-C", str(root), *args], capture_output=True, text=True)
    except OSError:
        return None
    return done.stdout.strip() if done.returncode == 0 else None


def _rerun_refusal(root: Path, repeat: dict[str, Any] | None, rerun_of: str, prereg: str) -> str | None:
    if repeat is None:
        return f"--rerun-of {rerun_of}: no rejected row is a repeat of this experiment"
    if rerun_of != repeat["id"]:
        return f"--rerun-of {rerun_of}: the repeat to name is {repeat['id']}"
    if _unsafe(prereg):
        return f"--prereg is not a safe repository path: {prereg}"
    if _git(root, "ls-files", "--error-unmatch", "--", prereg) is None:
        return f"--prereg is not tracked by git: {prereg}"
    if repeat["prereg"] is not None and PurePosixPath(prereg) == PurePosixPath(repeat["prereg"]):
        return f"--prereg is the preregistration of {rerun_of}; a rerun needs a new one"
    try:
        text = _read(root / prereg)
    except (OSError, UnicodeDecodeError) as e:
        return f"cannot read --prereg {prereg}: {e}"
    if rerun_of not in text:
        return f"--prereg {prereg} does not name {rerun_of}"
    return None


_LOG_PATH = "benchmarks/experiments.jsonl"


def require_new(
    start: Path, subsystem: str, config: Path, rerun_of: str | None = None, prereg: str | None = None
) -> None:
    if subsystem not in SUBSYSTEMS:
        raise ExperimentError(f"subsystem must be one of {', '.join(SUBSYSTEMS)}")
    if (rerun_of is None) != (prereg is None):
        raise ExperimentError("rerun_of and prereg go together")
    top = _git(start, "rev-parse", "--show-toplevel")
    if top is None:
        raise ExperimentError(f"{start} is not in a git checkout, so {_LOG_PATH} cannot be read")
    root = Path(top)
    rows = load(root / _LOG_PATH)
    messages = validate(rows, root)
    if messages:
        raise ExperimentError("; ".join(messages))
    repeat = find_repeat(rows, subsystem, fingerprint(config))
    if rerun_of is not None and prereg is not None:
        refusal = _rerun_refusal(root, repeat, rerun_of, prereg)
        if refusal:
            raise ExperimentError(f"blocked: {repeat['id'] if repeat else rerun_of}: {refusal}")
    elif repeat is not None:
        raise ExperimentError(f"blocked: {repeat['id']} rejected the same subsystem, config, data and model")


def _git_bytes(root: Path, *args: str) -> bytes:
    try:
        done = subprocess.run(["git", "-C", str(root), *args], capture_output=True)
    except OSError as e:
        raise ExperimentError(f"git failed: {e}") from e
    if done.returncode != 0:
        reason = done.stderr.decode("utf-8", "replace").strip()
        raise ExperimentError(f"git {args[0]} failed: {reason}")
    return done.stdout


def _git_lines(root: Path, *args: str) -> list[str]:
    return _git_bytes(root, *args).decode("utf-8", "replace").split()


def _log_at(root: Path, commit: str) -> str:
    if not _git_bytes(root, "ls-tree", "--name-only", commit, "--", _LOG_PATH):
        return ""
    try:
        return _git_bytes(root, "show", f"{commit}:{_LOG_PATH}").decode("utf-8")
    except UnicodeDecodeError as e:
        raise ExperimentError(f"{_LOG_PATH} at {commit[:7]} is not UTF-8") from e


def _is_evaluation(path: str) -> bool:
    return any(path.startswith(glob[:-2]) if glob.endswith("/**") else path == glob for glob in EVALUATION_GLOBS)


def _first_commit(root: Path, head: str, path: str) -> str | None:
    commits = _git_lines(root, "--literal-pathspecs", "log", "--reverse", "--format=%H", head, "--", path)
    return commits[0] if commits else None


def _prereg_precedes(root: Path, head: str, row: dict[str, Any]) -> bool:
    if row["prereg"] is None or row["holdout"] is None:
        return False
    prereg = _first_commit(root, head, row["prereg"])
    holdout = _first_commit(root, head, row["holdout"])
    if prereg is None or holdout is None or prereg == holdout:
        return False
    done = subprocess.run(["git", "-C", str(root), "merge-base", "--is-ancestor", prereg, holdout], capture_output=True)
    if done.returncode not in (0, 1):
        raise ExperimentError("git merge-base failed")
    return done.returncode == 0


def _promotion_problems(root: Path, head: str, row: dict[str, Any], changed: list[str]) -> list[str]:
    cited = {row[field] for field in _PATH_FIELDS if row[field] is not None} | set(row["result_files"])
    own = {PurePosixPath(path).as_posix() for path in cited}
    touched = [path for path in changed if path != _LOG_PATH and (path in own or _is_evaluation(path))]
    problems = []
    if touched:
        problems.append(f"{row['id']} is promoted in a commit that changes evaluation files: {', '.join(touched)}")
    if not _prereg_precedes(root, head, row):
        problems.append(f"{row['id']}: the prereg must be committed before the holdout result")
    return problems


def _commit_problems(root: Path, head: str, commit: str) -> list[str]:
    names = _git_bytes(root, "diff-tree", "--root", "--no-commit-id", "--name-only", "-r", "-z", commit)
    changed = [name for name in names.decode("utf-8", "replace").split("\0") if name]
    if _LOG_PATH not in changed:
        return []
    parents = _git_lines(root, "rev-list", "--parents", "-n", "1", commit)[1:]
    old = _log_at(root, parents[0]) if parents else ""
    new = _log_at(root, commit)
    try:
        check_append_only(old, new)
        added = _parse_log(new)[old.count("\n") :]
    except ExperimentError as e:
        return [str(e)]
    return [
        problem
        for row in added
        if row["outcome"] == "promoted"
        for problem in _promotion_problems(root, head, row, changed)
    ]


def _merge_problems(root: Path, merge: str) -> list[str]:
    parents = _git_lines(root, "rev-list", "--parents", "-n", "1", merge)[1:]
    inherited = {content for parent in parents for content in _log_at(root, parent).split("\n")}
    log = _log_at(root, merge)
    try:
        rows = _parse_log(log)
    except ExperimentError as e:
        return [str(e)]
    return [
        f"{row['id']} is promoted by a merge commit; add the row in a commit of its own"
        for row, content in zip(rows, log.split("\n"), strict=False)
        if row["outcome"] == "promoted" and content not in inherited
    ]


def verify_commits(root: Path, base: str, head: str = "HEAD") -> list[str]:
    base, head = (
        _git_bytes(root, "rev-parse", "--verify", "--end-of-options", f"{rev}^{{commit}}").decode().strip()
        for rev in (base, head)
    )
    messages = [
        f"{commit[:7]}: {problem}"
        for commit in _git_lines(root, "rev-list", "--reverse", "--no-merges", f"{base}..{head}")
        for problem in _commit_problems(root, head, commit)
    ]
    messages += [
        f"{merge[:7]}: {problem}"
        for merge in _git_lines(root, "rev-list", "--reverse", "--merges", f"{base}..{head}")
        for problem in _merge_problems(root, merge)
    ]
    try:
        check_append_only(_log_at(root, base), _log_at(root, head))
    except ExperimentError as e:
        messages.append(f"{head[:7]}: {e}")
    return messages


def _verify_command(args: argparse.Namespace, root: Path, path: Path) -> int:
    messages = verify_commits(root, args.base, args.head)
    for message in messages:
        print(message, file=sys.stderr)
    return 1 if messages else 0


def _validate_command(args: argparse.Namespace, root: Path, path: Path) -> int:
    try:
        text = _read(path)
    except (OSError, UnicodeDecodeError) as e:
        print(f"experiments: cannot read {path}: {e}", file=sys.stderr)
        return 2
    try:
        rows = _parse_log(text)
    except ExperimentError as e:
        print(f"experiments: {e}", file=sys.stderr)
        return 1
    messages = validate(rows, root)
    for message in messages:
        print(message, file=sys.stderr)
    if messages:
        return 1
    print(f"valid: {len(rows)} rows")
    return 0


def _check_command(args: argparse.Namespace, root: Path, path: Path) -> int:
    if (args.rerun_of is None) != (args.prereg is None):
        print("experiments: --rerun-of and --prereg go together", file=sys.stderr)
        return 2
    rows = load(path)
    messages = validate(rows, root)
    if messages:
        for message in messages:
            print(message, file=sys.stderr)
        return 2
    config = Path(args.config)
    fp = fingerprint(config)
    resolved = config.resolve()
    inside = resolved.is_relative_to(root.resolve())
    config_path = resolved.relative_to(root.resolve()).as_posix() if inside else config.name
    code = args.code if args.code is not None else _git(root, "rev-parse", "HEAD")
    today = args.date if args.date is not None else datetime.now(UTC).date().isoformat()
    draft = draft_row(rows, args.subsystem, fp, config_path, code, today)

    repeat = find_repeat(rows, args.subsystem, fp)
    if args.rerun_of is not None:
        refusal = _rerun_refusal(root, repeat, args.rerun_of, args.prereg)
        if refusal:
            print(refusal, file=sys.stderr)
            return 1
        draft.update(prereg=args.prereg, change=f"rerun of {args.rerun_of}")
        _check_row(draft, None)
    elif repeat is not None:
        print(f"blocked: {repeat['id']} rejected the same subsystem, config, data and model", file=sys.stderr)
        print(json.dumps(repeat), file=sys.stderr)
        return 1

    printed = json.dumps(draft)
    if args.out is not None:
        out = Path(args.out)
        if out.resolve() == path.resolve():
            print("experiments: --out must not be the experiment log", file=sys.stderr)
            return 2
        out.write_text(printed + "\n", encoding="utf-8", newline="\n")
    if args.rerun_of is not None:
        print(f"rerun of {args.rerun_of} allowed by {args.prereg}", file=sys.stderr)
    else:
        for row in near_repeats(rows, args.subsystem, fp):
            print(f"possible repeat: {row['id']} ({row['outcome']})", file=sys.stderr)
    print(printed)
    return 0


def add_commands(parser: argparse.ArgumentParser) -> list[argparse.ArgumentParser]:
    sub = parser.add_subparsers(required=True)
    check_log = sub.add_parser("validate", help="validate the experiment log")
    check_log.set_defaults(run=_validate_command)
    check = sub.add_parser("check", help="refuse a repeat of a rejected experiment and draft its row")
    check.add_argument("--subsystem", required=True, choices=SUBSYSTEMS)
    check.add_argument("--config", required=True, help="JSON object with string keys data and model")
    check.add_argument("--code", help="commit of the run; default: HEAD of the root")
    check.add_argument("--date", help="YYYY-MM-DD; default: today in UTC")
    check.add_argument("--out", help="also write the draft row to this file")
    check.add_argument("--rerun-of", help="id of the rejected row to run again")
    check.add_argument("--prereg", help="tracked addendum that names the rejected row")
    check.set_defaults(run=_check_command)
    for command in (check_log, check):
        command.add_argument("--file", help="experiment log; default: <root>/benchmarks/experiments.jsonl")
        command.add_argument("--root", help="repository root")
    verify = sub.add_parser("verify-commits", help="check each commit that changes the experiment log")
    verify.add_argument("--base", required=True, help="commits after this one are checked")
    verify.add_argument("--head", default="HEAD")
    verify.add_argument("--root", help="repository root")
    verify.set_defaults(run=_verify_command, file=None)
    return [check_log, check, verify]


def main(argv: Sequence[str] | None = None) -> int:
    parser = argparse.ArgumentParser(prog="lumen-lab experiments")
    add_commands(parser)
    try:
        args = parser.parse_args(argv)
    except SystemExit as e:
        return 2 if e.code else 0
    return run(args)


def run(args: argparse.Namespace) -> int:
    root = Path(args.root) if args.root is not None else DEFAULT_FILE.parents[1]
    path = Path(args.file) if args.file is not None else root / "benchmarks" / "experiments.jsonl"
    try:
        status: int = args.run(args, root, path)
    except (ExperimentError, OSError) as e:
        print(f"experiments: {e}", file=sys.stderr)
        return 2
    return status
