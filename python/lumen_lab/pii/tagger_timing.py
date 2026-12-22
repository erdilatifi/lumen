from __future__ import annotations

import argparse
import hashlib
import importlib
import json
import statistics
import subprocess
import sys
import time
from collections.abc import Mapping, Sequence
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import Any

from lumen_lab.pii import tagger
from lumen_lab.pii.export_tagger import LIMITS
from lumen_lab.pii.run import quantile
from lumen_lab.pii.tagger_quality import SPANS_SHA256, TARGET, TARGET_SHA256
from lumen_lab.pii.worker import fingerprint

PROCESSOR = "AMD Ryzen 7 5700U"
THREADS = 5
PASSES = 3
ATTEMPTS = 6
MAX_BACKGROUND = 0.10
MIN_FREE_MB = 1000
WINDOW_S = 60
PATIENCE_S = 1800
BUILDERS = frozenset({"cargo.exe", "rustc.exe", "link.exe", "com.docker.backend.exe"})
LIMIT = LIMITS["p95_ms_per_1000_chars"]


@dataclass(frozen=True)
class Clock:
    idle: int
    total: int
    own: float


def windows() -> Any:
    return importlib.import_module("ctypes").windll.kernel32


def clock() -> Clock:
    ctypes = importlib.import_module("ctypes")
    idle, kernel, user = (ctypes.c_ulonglong() for _ in range(3))
    if not windows().GetSystemTimes(ctypes.byref(idle), ctypes.byref(kernel), ctypes.byref(user)):
        raise OSError("GetSystemTimes failed")
    return Clock(idle.value, kernel.value + user.value, time.process_time() * 1e7)


def background(before: Clock, after: Clock) -> float:
    busy = (after.total - before.total) - (after.idle - before.idle) - (after.own - before.own)
    return max(0.0, busy / (after.total - before.total))


def free_mb() -> float:
    ctypes = importlib.import_module("ctypes")
    status = (ctypes.c_ulonglong * 8)()
    ctypes.cast(status, ctypes.POINTER(ctypes.c_ulong))[0] = ctypes.sizeof(status)
    if not windows().GlobalMemoryStatusEx(ctypes.byref(status)):
        raise OSError("GlobalMemoryStatusEx failed")
    return float(status[2]) / 2**20


def on_mains() -> bool:
    ctypes = importlib.import_module("ctypes")
    status = (ctypes.c_ubyte * 12)()
    if not windows().GetSystemPowerStatus(ctypes.byref(status)):
        raise OSError("GetSystemPowerStatus failed")
    return int(status[0]) == 1


def processor() -> str:
    registry = importlib.import_module("winreg")
    path = r"HARDWARE\DESCRIPTION\System\CentralProcessor\0"
    with registry.OpenKey(registry.HKEY_LOCAL_MACHINE, path) as key:
        return str(registry.QueryValueEx(key, "ProcessorNameString")[0]).strip()


def builders() -> list[str]:
    listed = subprocess.run(["tasklist", "/fo", "csv", "/nh"], capture_output=True, text=True, check=True).stdout
    return sorted({line.split('","')[0].strip('"').lower() for line in listed.splitlines()} & BUILDERS)


def obstacles(load: float, free: float, mains: bool, running: Sequence[str]) -> list[str]:
    found = []
    if load > MAX_BACKGROUND:
        found.append(f"background load {load:.1%}")
    if free < MIN_FREE_MB:
        found.append(f"{free:.0f} MB free")
    if not mains:
        found.append("on battery")
    if running:
        found.append("running: " + ", ".join(running))
    return found


def wait_until_quiet() -> dict[str, float]:
    deadline = time.monotonic() + PATIENCE_S
    while True:
        before = clock()
        time.sleep(WINDOW_S)
        load, free = background(before, clock()), free_mb()
        found = obstacles(load, free, on_mains(), builders())
        if not found:
            return {"background": load, "free_mb": free}
        print("waiting: " + "; ".join(found), flush=True)
        if time.monotonic() > deadline:
            raise SystemExit("the machine did not become quiet, so no pass was started")


def read_docs(path: Path, counted: Mapping[str, Any]) -> list[dict[str, str]]:
    rows = [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines()]
    if {r["id"]: fingerprint(r["text"]) for r in rows} != {k: v["text"] for k, v in counted.items()}:
        raise ValueError("the documents are not those of the counted run")
    return rows


def one_pass(folder: Path, docs: Path, spans: Path, out: Path) -> None:
    raw = spans.read_bytes()
    if hashlib.sha256(raw).hexdigest() != SPANS_SHA256:
        raise ValueError("the spans are not the ones of the counted run")
    if hashlib.sha256((folder / "model.onnx").read_bytes()).hexdigest() != TARGET_SHA256:
        raise ValueError("the model is not the build under test")
    counted = json.loads(raw)["docs"]
    rows = read_docs(docs, counted)
    windows().SetThreadExecutionState(0x80000001)
    started = wait_until_quiet()
    before = clock()
    replies = tagger.tag(TARGET, folder, rows, THREADS)["docs"]
    load, mains = background(before, clock()), on_mains()
    changed = [
        r["id"]
        for r in rows
        if tagger.differences(
            [(a, b, s, label) for a, b, s, label in replies[r["id"]]["spans"]],
            [(a, b, s, label) for a, b, s, label in counted[r["id"]]["spans"]],
            tagger.THRESHOLD,
        )
    ]
    per = {r["id"]: replies[r["id"]]["ms"] * 1000 / len(r["text"]) for r in rows}
    result = {
        "valid": load <= MAX_BACKGROUND and mains,
        "before": started,
        "background": load,
        "on_mains": mains,
        "documents": len(rows),
        "documents_with_other_spans": len(changed),
        "p50_ms_per_1000_chars": quantile(list(per.values()), 0.5),
        "p95_ms_per_1000_chars": quantile(list(per.values()), 0.95),
        "ms_per_1000_chars": per,
    }
    out.write_text(json.dumps(result, indent=1) + "\n", encoding="utf-8", newline="\n")
    print("pass finished: " + ("valid" if result["valid"] else f"void, background load {load:.1%}"), flush=True)


def decide(passes: Sequence[Mapping[str, Any]]) -> dict[str, Any]:
    valid = [p["p95_ms_per_1000_chars"] for p in passes if p["valid"]][:PASSES]
    if len(valid) < PASSES:
        return {"p95_of_valid_passes": valid, "median_p95": None, "limit": LIMIT, "passes": None}
    median = statistics.median(valid)
    return {"p95_of_valid_passes": valid, "median_p95": median, "limit": LIMIT, "passes": median <= LIMIT}


@dataclass(frozen=True)
class Machine:
    processor: str
    system: str
    onnxruntime: str
    threads: int


def machine() -> Machine:
    version = str(importlib.import_module("onnxruntime").__version__)
    found = Machine(processor(), importlib.import_module("platform").platform(), version, THREADS)
    if not found.processor.startswith(PROCESSOR):
        raise SystemExit(f"the rule names {PROCESSOR}, this is {found.processor}")
    return found


def run_all(folder: Path, docs: Path, spans: Path, out: Path) -> None:
    if out.exists() and any(out.iterdir()):
        raise SystemExit("the build has been timed already")
    named = machine()
    out.mkdir(parents=True, exist_ok=True)
    passes: list[dict[str, Any]] = []
    crashed = 0
    for attempt in range(1, ATTEMPTS + 1):
        target = out / f"pass-{attempt}.json"
        command = [sys.executable, "-m", "lumen_lab.pii.tagger_timing", "pass"]
        command += ["--folder", str(folder), "--docs", str(docs), "--spans", str(spans), "--out", str(target)]
        code = subprocess.run(command, check=False).returncode
        if target.exists():
            passes.append(json.loads(target.read_text(encoding="utf-8")))
        else:
            crashed += 1
            print(f"attempt {attempt} gave no figures, exit code {code}", flush=True)
        if sum(p["valid"] for p in passes) == PASSES:
            break
    result: dict[str, Any] = {"build": {"name": TARGET, "sha256": TARGET_SHA256}, "machine": asdict(named)}
    result |= {"attempts": attempt, "without_figures": crashed, "void": sum(not p["valid"] for p in passes)}
    result |= decide(passes)
    (out / "timing.json").write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8", newline="\n")
    print(json.dumps(result, indent=2))


def main() -> None:
    parser = argparse.ArgumentParser(prog="python -m lumen_lab.pii.tagger_timing")
    parser.add_argument("stage", choices=("run", "pass"))
    for name in ("folder", "docs", "spans", "out"):
        parser.add_argument(f"--{name}", type=Path, required=True)
    args = parser.parse_args()
    {"run": run_all, "pass": one_pass}[args.stage](args.folder, args.docs, args.spans, args.out)


if __name__ == "__main__":
    main()
