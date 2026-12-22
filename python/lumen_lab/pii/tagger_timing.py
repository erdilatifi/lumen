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

TARGET = "ettin-68m-blocks"
TARGET_SHA256 = "4d37d061c91fd7584187dea30a023dbeb1f28d00d9460a7a10dfe16a38be629e"
FILES = {
    "model.onnx": TARGET_SHA256,
    "tokenizer.json": "c7a995f78d60cc3c253902f4b5becfe2f9d0b44f78e6e2f81a343a0cb71789e6",
    "config.json": "7706ce97e86e93bba7718591de4d2fc9e78cfcbc72eb98ddfdbce83fcf638150",
}
SOFTWARE = {"onnxruntime": "1.32.0", "tokenizers": "0.23.3"}
OUT = Path(__file__).resolve().parents[3] / "benchmarks" / "results" / "pii" / "tagger" / "ettin-timing"
SPANS_SHA256 = "07a4aeae16ae23df1d56a0c4d20dd136f468fad1a6ebec7952d310d7d02ef4c3"
PROCESSOR = "AMD Ryzen 7 5700U"
THREADS = 2
PASSES = 3
ATTEMPTS = 6
PRODUCT_THREADS = 5
PRODUCT_PASSES = 1
PRODUCT_ATTEMPTS = 2
NOT_QUIET = 3
MAX_BACKGROUND = 0.10
MIN_FREE_MB = 1000
WINDOW_S = 60
PATIENCE_S = 1800
BUILDERS = frozenset({"cargo.exe", "rustc.exe", "link.exe", "com.docker.backend.exe"})
LIMIT = 400.0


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
            print("the machine did not become quiet, so no pass was started", flush=True)
            raise SystemExit(NOT_QUIET)


def read_docs(path: Path, counted: Mapping[str, Any]) -> list[dict[str, str]]:
    from lumen_lab.pii.worker import fingerprint

    rows = [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines()]
    if {r["id"]: fingerprint(r["text"]) for r in rows} != {k: v["text"] for k, v in counted.items()}:
        raise ValueError("the documents are not those of the counted run")
    return rows


def is_valid(load: float, mains: bool) -> bool:
    return load <= MAX_BACKGROUND and mains


def save(path: Path, result: Mapping[str, Any]) -> None:
    part = path.with_suffix(".part")
    part.write_text(json.dumps(result, indent=1) + "\n", encoding="utf-8", newline="\n")
    part.replace(path)


def software() -> dict[str, str]:
    version = importlib.import_module("importlib.metadata").version
    found = {name: str(version(name)) for name in SOFTWARE}
    if found != SOFTWARE:
        raise SystemExit(f"the rule fixes {SOFTWARE}, this is {found}")
    return found


def files(folder: Path) -> dict[str, str]:
    found = {name: hashlib.sha256((folder / name).read_bytes()).hexdigest() for name in FILES}
    wrong = [name for name in FILES if found[name] != FILES[name]]
    if wrong:
        raise SystemExit(f"not the build under test: {', '.join(wrong)}")
    return found


def one_pass(folder: Path, docs: Path, spans: Path, out: Path, threads: int) -> None:
    windows().SetThreadExecutionState(0x80000001)
    quiet = wait_until_quiet()
    from lumen_lab.pii import run, tagger

    raw = spans.read_bytes()
    if hashlib.sha256(raw).hexdigest() != SPANS_SHA256:
        raise ValueError("the spans are not the ones of the counted run")
    used = {"software": software(), "files": files(folder)}
    counted = json.loads(raw)["docs"]
    rows = read_docs(docs, counted)
    out.with_suffix(".started").touch(exist_ok=False)
    before = clock()
    replies = tagger.tag(TARGET, folder, rows, threads)["docs"]
    load, mains = background(before, clock()), on_mains()
    valid = is_valid(load, mains)
    print("pass finished: " + ("valid" if valid else f"void, background load {load:.1%}"), flush=True)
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
    result = used | {
        "valid": valid,
        "threads": threads,
        "before": quiet,
        "background": load,
        "on_mains": mains,
        "documents": len(rows),
        "documents_with_other_spans": len(changed),
        "p50_ms_per_1000_chars": run.quantile(list(per.values()), 0.5),
        "p95_ms_per_1000_chars": run.quantile(list(per.values()), 0.95),
        "ms_per_1000_chars": per,
    }
    save(out, result)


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


def machine() -> Machine:
    found = Machine(processor(), importlib.import_module("platform").platform())
    if not found.processor.startswith(PROCESSOR):
        raise SystemExit(f"the rule names {PROCESSOR}, this is {found.processor}")
    return found


def finished(out: Path, kind: str) -> list[dict[str, Any]]:
    return [json.loads(p.read_text(encoding="utf-8")) for p in sorted(out.glob(f"{kind}-*.json"))]


def series(kind: str, threads: int, wanted: int, most: int, paths: Mapping[str, Path], out: Path) -> dict[str, Any]:
    while True:
        started = len(list(out.glob(f"{kind}-*.started")))
        passes = finished(out, kind)
        if sum(p["valid"] for p in passes) >= wanted or started >= most:
            void = sum(not p["valid"] for p in passes)
            return {"threads": threads, "started": started, "void": void, "without_figures": started - len(passes)}
        command = [sys.executable, "-m", "lumen_lab.pii.tagger_timing", "pass", "--threads", str(threads)]
        command += [part for name, path in paths.items() for part in (f"--{name}", str(path))]
        command += ["--out", str(out / f"{kind}-{started + 1}.json")]
        code = subprocess.run(command, check=False).returncode
        if len(list(out.glob(f"{kind}-*.started"))) == started:
            raise SystemExit(f"no pass was started, exit code {code}")


def run_all(folder: Path, docs: Path, spans: Path) -> None:
    out = OUT
    if (out / "timing.json").exists() and (out / "product.json").exists():
        raise SystemExit("the build has been timed already")
    head = {"build": TARGET, "files": files(folder), "software": software(), "machine": asdict(machine())}
    out.mkdir(parents=True, exist_ok=True)
    paths = {"folder": folder, "docs": docs, "spans": spans}
    if not (out / "timing.json").exists():
        counts = series("counted", THREADS, PASSES, ATTEMPTS, paths, out)
        save(out / "timing.json", head | counts | decide(finished(out, "counted")))
    if decide(finished(out, "counted"))["passes"] is None:
        raise SystemExit("three valid passes were not reached, so there is no result")
    counts = series("product", PRODUCT_THREADS, PRODUCT_PASSES, PRODUCT_ATTEMPTS, paths, out)
    valid = [p["p95_ms_per_1000_chars"] for p in finished(out, "product") if p["valid"]]
    save(out / "product.json", head | counts | {"p95_of_valid_passes": valid, "decides": False})
    print("finished", flush=True)


def main() -> None:
    parser = argparse.ArgumentParser(prog="python -m lumen_lab.pii.tagger_timing")
    parser.add_argument("stage", choices=("run", "pass"))
    parser.add_argument("--threads", type=int, choices=(THREADS, PRODUCT_THREADS), default=THREADS)
    for name in ("folder", "docs", "spans"):
        parser.add_argument(f"--{name}", type=Path, required=True)
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    if args.stage == "run":
        if args.out is not None:
            parser.error(f"the results go to {OUT} and nowhere else")
        run_all(args.folder, args.docs, args.spans)
    else:
        if args.out is None or args.out.resolve().parent != OUT:
            parser.error(f"a pass is saved in {OUT} and nowhere else")
        one_pass(args.folder, args.docs, args.spans, args.out, args.threads)


if __name__ == "__main__":
    main()
