import json
import os
import platform
import subprocess
import sys
import time
from collections.abc import Sequence
from importlib import metadata
from pathlib import Path
from typing import Any

from lumen_lab.paths import ROOT

RESULTS = "benchmarks/results/capeval"
SEEDS = (0, 1, 2, 3, 4)
PREREG = "docs/prereg/2026-12-16-capability-eval.md"
MAX_QUOTED = 200


def relative(path: Path) -> str:
    resolved = path.resolve()
    return resolved.relative_to(ROOT).as_posix() if resolved.is_relative_to(ROOT) else path.name


def git_commit() -> str:
    explicit = os.environ.get("CAPEVAL_COMMIT") or os.environ.get("GITHUB_SHA")
    if explicit:
        return explicit
    done = subprocess.run(["git", "rev-parse", "HEAD"], cwd=ROOT, capture_output=True, text=True, check=False)
    return done.stdout.strip() or "unknown"


def versions(packages: Sequence[str]) -> dict[str, str]:
    out: dict[str, str] = {}
    for name in packages:
        try:
            out[name] = metadata.version(name)
        except metadata.PackageNotFoundError:
            out[name] = "not installed"
    return out


def scope_peak_bytes() -> int | None:
    try:
        group = Path("/proc/self/cgroup").read_text().strip().splitlines()[-1].split(":", 2)[2]
        if not group.endswith(".scope"):
            return None
        return int(Path(f"/sys/fs/cgroup{group}/memory.peak").read_text())
    except (OSError, IndexError, ValueError):
        return None


def peak_rss_mb() -> dict[str, float] | None:
    if sys.platform == "win32":
        return None
    import resource

    own = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss / 1024
    child = resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss / 1024
    out = {"python": round(own, 1), "largest_child": round(child, 1)}
    scope = scope_peak_bytes()
    if scope is not None:
        out["scope"] = round(scope / 2**20, 1)
    return out


class Provenance:
    def __init__(self, job: str, packages: Sequence[str] = (), smoke: bool = False) -> None:
        self.job = job
        self.packages = tuple(packages)
        self.smoke = smoke
        self.started = time.monotonic()
        self.inputs: list[str] = []

    def record(self, path: Path) -> None:
        self.inputs.append(relative(path))

    def finish(self) -> dict[str, Any]:
        return {
            "job": self.job,
            "smoke": self.smoke,
            "commit": git_commit(),
            "run_id": os.environ.get("GITHUB_RUN_ID", "local"),
            "prereg": PREREG,
            "platform": platform.platform(),
            "python": platform.python_version(),
            "versions": versions(self.packages),
            "inputs": self.inputs,
            "peak_rss_mb": peak_rss_mb(),
            "wall_seconds": round(time.monotonic() - self.started, 1),
        }


def write_json(path: Path, value: Any) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, indent=1, sort_keys=True) + "\n", encoding="utf-8", newline="\n")


def read_json(path: Path) -> Any:
    return json.loads(path.read_text(encoding="utf-8"))


def long_strings(value: Any) -> list[str]:
    if isinstance(value, str):
        return [value] if len(value) > MAX_QUOTED else []
    if isinstance(value, dict):
        return [s for k, v in value.items() for s in long_strings(k) + long_strings(v)]
    if isinstance(value, list):
        return [s for v in value for s in long_strings(v)]
    return []


def leaked_rows(directory: Path, dataset_texts: Sequence[str]) -> list[str]:
    corpus = "\n".join(dataset_texts)
    found: list[str] = []
    for path in sorted(directory.rglob("*")):
        if not path.is_file():
            continue
        text = path.read_text(encoding="utf-8", errors="replace")
        strings = long_strings(json.loads(text)) if path.suffix == ".json" else text.splitlines()
        found.extend(relative(path) for s in strings if len(s) > MAX_QUOTED and s in corpus)
    return found
