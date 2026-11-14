import hashlib
import json
import os
import shutil
import subprocess
from dataclasses import dataclass, field
from pathlib import Path, PurePosixPath

import yaml

from lumen_lab.paths import CORPORA_DIR, CORPORA_FILE


@dataclass(frozen=True)
class Corpus:
    name: str
    repo: str
    commit: str
    include: list[str]
    exclude: list[str] = field(default_factory=list)
    role: str = ""
    license: str = ""


def load_corpora(path: Path = CORPORA_FILE) -> list[Corpus]:
    raw = yaml.safe_load(path.read_text(encoding="utf-8"))["corpora"]
    keys = Corpus.__dataclass_fields__.keys()
    return [Corpus(**{k: v for k, v in entry.items() if k in keys}) for entry in raw]


def matches(path: str, include: list[str], exclude: list[str]) -> bool:
    p = PurePosixPath(path)
    return any(p.full_match(g) for g in include) and not any(p.full_match(g) for g in exclude)


def git(cwd: Path, *args: str) -> None:
    hardening = ["-c", "core.hooksPath=/dev/null", "-c", "protocol.file.allow=never"]
    subprocess.run(["git", *hardening, *args], cwd=cwd, check=True, env={**os.environ, "GIT_TERMINAL_PROMPT": "0"})


def checkout(corpus: Corpus, root: Path) -> Path:
    repo = root / ".repos" / corpus.name
    if (repo / ".git").is_dir() and _head(repo) == corpus.commit:
        return repo
    shutil.rmtree(repo, ignore_errors=True)
    repo.mkdir(parents=True)
    git(repo, "init", "--quiet")
    git(repo, "fetch", "--quiet", "--depth", "1", "--no-recurse-submodules", corpus.repo, corpus.commit)
    git(repo, "checkout", "--quiet", "FETCH_HEAD")
    return repo


def _head(repo: Path) -> str:
    result = subprocess.run(["git", "rev-parse", "HEAD"], cwd=repo, capture_output=True, text=True, check=False)
    return result.stdout.strip()


def fetch(corpus: Corpus, root: Path = CORPORA_DIR) -> dict[str, object]:
    repo = checkout(corpus, root)
    files = root / corpus.name
    shutil.rmtree(files, ignore_errors=True)
    manifest: dict[str, str] = {}
    for path in sorted(repo.rglob("*")):
        rel = path.relative_to(repo).as_posix()
        if not path.is_file() or rel.startswith(".git/") or not matches(rel, corpus.include, corpus.exclude):
            continue
        target = files / rel
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(path, target)
        manifest[rel] = hashlib.sha256(path.read_bytes()).hexdigest()
    record: dict[str, object] = {"name": corpus.name, "repo": corpus.repo, "commit": corpus.commit, "files": manifest}
    (root / f"{corpus.name}.manifest.json").write_text(json.dumps(record, indent=2), encoding="utf-8")
    return record
