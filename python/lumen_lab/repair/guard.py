import argparse
import hashlib
import json
import re
import subprocess
from collections.abc import Callable
from pathlib import Path
from typing import Any

from lumen_lab.paths import ROOT
from lumen_lab.repair.questions import FEWEST_PRACTICE, FILES

WORKFLOW = ".github/workflows/repair-linux.yml"
FROZEN = "benchmarks/repair/frozen.json"
PRACTICE = "benchmarks/repair/practice.json"
QUESTIONS = tuple(f"benchmarks/repair/{name}" for name in ("questions-k.jsonl", *FILES))
MODES = ("practice", "scored")
MAIN = "refs/heads/main"
HEX = re.compile(r"[0-9a-f]{40}")

Show = Callable[[str, str], bytes]


class Refused(RuntimeError):
    pass


def git_show(root: Path) -> Show:
    def show(commit: str, path: str) -> bytes:
        done = subprocess.run(["git", "show", f"{commit}:{path}"], cwd=root, capture_output=True, check=False)
        if done.returncode:
            raise Refused(f"{path} is not in the frozen commit {commit}")
        return done.stdout

    return show


def _hash(data: bytes) -> str:
    return hashlib.sha256(data.replace(b"\r\n", b"\n")).hexdigest()


def check(mode: str, root: Path, ref: str, show: Show, owner_approved: bool = False) -> str:
    if mode not in MODES:
        raise Refused(f"unknown mode {mode}")
    if ref != MAIN:
        raise Refused(f"a {mode} run starts only from main, not {ref}")
    if not (root / FROZEN).is_file():
        raise Refused(f"{FROZEN} does not exist, so nothing is frozen")
    frozen: dict[str, Any] = json.loads((root / FROZEN).read_text(encoding="utf-8"))
    commit, files = str(frozen["commit"]), frozen["files"]
    if not HEX.fullmatch(commit):
        raise Refused("the frozen commit is not a full commit id")
    missing = [path for path in QUESTIONS if path not in files]
    if missing:
        raise Refused(f"no frozen hash for {missing[0]}")
    addendum = (root / frozen["addendum"]).read_text(encoding="utf-8")
    for value in (commit, frozen["workflow_sha256"], *files.values()):
        if value not in addendum:
            raise Refused(f"the addendum does not name {value}")
    for path, digest in files.items():
        if _hash(show(commit, path)) != digest:
            raise Refused(f"{path} in the frozen commit does not have the frozen hash")
    running = _hash((root / WORKFLOW).read_bytes())
    if not running == _hash(show(commit, WORKFLOW)) == frozen["workflow_sha256"]:
        raise Refused("the workflow file differs from the one in the frozen commit")
    practice = show(commit, "benchmarks/repair/questions-practice.jsonl").splitlines()
    if len([line for line in practice if line.strip()]) < FEWEST_PRACTICE:
        raise Refused(f"fewer than {FEWEST_PRACTICE} practice questions; an addendum has to say how more are written")
    if mode == "scored":
        _scored(root, commit, owner_approved)
    return commit


def _scored(root: Path, commit: str, owner_approved: bool) -> None:
    if not owner_approved:
        raise Refused("the scored run needs the owner's yes")
    if not (root / PRACTICE).is_file():
        raise Refused(f"{PRACTICE} does not exist, so there is no valid practice run")
    result = json.loads((root / PRACTICE).read_text(encoding="utf-8"))
    if result["commit"] != commit:
        raise Refused("the practice run was made on another commit")
    if result["void"]:
        raise Refused("the practice run is void")
    if result["stop"]:
        raise Refused("the practice run stopped the stage")
    if result["verdicts_differ"]:
        raise Refused("verdicts differed between arms in the practice run")


def main(argv: list[str] | None = None) -> None:
    parser = argparse.ArgumentParser(description="refuse a practice or scored run that is not frozen")
    parser.add_argument("--mode", required=True, choices=MODES)
    parser.add_argument("--ref", required=True)
    parser.add_argument("--owner-approved", default="no", choices=("yes", "no"))
    args = parser.parse_args(argv)
    try:
        commit = check(args.mode, ROOT, args.ref, git_show(ROOT), args.owner_approved == "yes")
    except (Refused, KeyError, OSError, json.JSONDecodeError) as error:
        raise SystemExit(f"refused: {error}") from None
    print(commit)


if __name__ == "__main__":
    main()
