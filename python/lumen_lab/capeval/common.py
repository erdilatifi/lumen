import json
import os
import platform
import subprocess
import sys
import threading
import time
from collections.abc import Mapping, Sequence
from importlib import metadata
from pathlib import Path
from typing import Any

from lumen_lab import memcap
from lumen_lab.paths import ROOT

RESULTS = "benchmarks/results/capeval"
SEEDS = (0, 1, 2, 3, 4)
PREREG = "docs/prereg/2026-12-16-capability-eval.md"
MAX_QUOTED = 40
HEARTBEAT = "CAPEVAL_PROGRESS_SECONDS"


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
    folder = memcap.scope()
    try:
        return None if folder is None else int((folder / "memory.peak").read_text())
    except (OSError, ValueError):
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


def clock(seconds: float) -> str:
    whole = int(seconds)
    return f"{whole // 3600:02d}:{whole % 3600 // 60:02d}:{whole % 60:02d}"


class Progress:
    def __init__(self, job: str, every: float | None = None) -> None:
        self.job = job
        self.every = every if every is not None else float(os.environ.get(HEARTBEAT, "60"))
        self.started = time.monotonic()
        self.name = "start"
        self.done = 0
        self.total: int | None = None
        self.stage_started = self.started
        self.seconds: dict[str, float] = {}
        self.lock = threading.Lock()
        self.stopped = threading.Event()
        self.thread: threading.Thread | None = None
        if self.every > 0:
            self.thread = threading.Thread(target=self.beat, daemon=True)
            self.thread.start()

    def line(self) -> str:
        count = f"{self.done}/{self.total}" if self.total is not None else str(self.done)
        now = time.monotonic()
        return (
            f"[capeval {self.job}] stage={self.name} items={count} "
            f"stage_elapsed={clock(now - self.stage_started)} elapsed={clock(now - self.started)}"
        )

    def say(self) -> None:
        print(self.line(), flush=True)

    def beat(self) -> None:
        while not self.stopped.wait(self.every):
            with self.lock:
                self.say()

    def close_stage(self) -> None:
        if self.name != "start":
            spent = time.monotonic() - self.stage_started
            self.seconds[self.name] = round(self.seconds.get(self.name, 0.0) + spent, 1)

    def stage(self, name: str, total: int | None = None) -> None:
        with self.lock:
            self.close_stage()
            self.name, self.done, self.total = name, 0, total
            self.stage_started = time.monotonic()
            self.say()

    def tick(self, n: int = 1) -> None:
        with self.lock:
            self.done += n

    def finish(self) -> dict[str, float]:
        self.stopped.set()
        with self.lock:
            self.close_stage()
            self.name = "done"
            self.say()
        return dict(self.seconds)


class Provenance:
    latest: "Provenance | None" = None

    def __init__(self, job: str, packages: Sequence[str] = (), smoke: bool = False) -> None:
        Provenance.latest = self
        self.job = job
        self.packages = tuple(packages)
        self.smoke = smoke
        self.started = time.monotonic()
        self.inputs: list[str] = []
        self.progress = Progress(job)

    def stage(self, name: str, total: int | None = None) -> None:
        self.progress.stage(name, total)

    def tick(self, n: int = 1) -> None:
        self.progress.tick(n)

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
            "oom_kills": memcap.oom_kills(),
            "wall_seconds": round(time.monotonic() - self.started, 1),
            "stage_seconds": self.progress.finish(),
        }


def tier_of(record: Mapping[str, Any]) -> str:
    return str(record.get("tier", "lite"))


def tier_fields(tier: str) -> dict[str, str]:
    return {} if tier == "lite" else {"tier": tier}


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
