import argparse
import datetime
import os
import platform
import statistics
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "sdk" / "python"))

from lumen_verify import _sidecar, check

PASSAGES = [
    "The cache is flushed when the server stops. Writes are batched every 200 ms.",
    "The index is rebuilt when the pipeline changes. A rebuild keeps the old index until it finishes.",
]
ANSWER = (
    "The cache is flushed when the server stops. A rebuild keeps the old index until it is done."
)


def cold() -> float:
    started = time.perf_counter()
    check(ANSWER, PASSAGES)
    elapsed = time.perf_counter() - started
    assert _sidecar._sidecar is not None
    _sidecar._sidecar.stop()
    _sidecar._sidecar = None
    return elapsed


def warm(runs: int) -> list[float]:
    check(ANSWER, PASSAGES)
    times = []
    for _ in range(runs):
        started = time.perf_counter()
        check(ANSWER, PASSAGES)
        times.append(time.perf_counter() - started)
    assert _sidecar._sidecar is not None
    _sidecar._sidecar.stop()
    _sidecar._sidecar = None
    return times


def machine() -> str:
    cpu = platform.processor() or platform.machine()
    return f"{platform.system()} {platform.release()}, {cpu}, {os.cpu_count()} logical CPUs"


def ms(seconds: float) -> str:
    return f"{seconds * 1000:.0f} ms"


def main() -> None:
    parser = argparse.ArgumentParser(description="Cold and warm timings of lumen_verify.check")
    parser.add_argument("--cold", type=int, default=3)
    parser.add_argument("--warm", type=int, default=20)
    parser.add_argument(
        "--out", type=Path, default=ROOT / "benchmarks" / "python-sdk" / "results.md"
    )
    args = parser.parse_args()
    version = subprocess.run(
        [_sidecar.binary(), "--version"], capture_output=True, text=True, check=True
    ).stdout.strip()
    build = "debug" if "debug" in Path(_sidecar.binary()).parts else "release"
    backend = check(ANSWER, PASSAGES)["verifier"]["backend"]
    assert _sidecar._sidecar is not None
    _sidecar._sidecar.stop()
    _sidecar._sidecar = None
    colds = [cold() for _ in range(args.cold)]
    warms = warm(args.warm)
    lines = [
        "# Python SDK timings",
        "",
        f"- Date: {datetime.date.today().isoformat()}",
        f"- Binary: {version}, {build} build",
        f"- Verifier: {backend}",
        f"- Machine: {machine()}",
        "- Workload: one answer of 2 sentences against 2 passages, standard assurance",
        "- Cold: first `check` in a fresh sidecar, which starts `lumen verify --stdio` and loads the verifier",
        "- Warm: later calls to the same sidecar",
        "",
        "| Case | Runs | Median | Min | Max |",
        "| --- | --- | --- | --- | --- |",
        f"| Cold | {len(colds)} | {ms(statistics.median(colds))} | {ms(min(colds))} | {ms(max(colds))} |",
        f"| Warm | {len(warms)} | {ms(statistics.median(warms))} | {ms(min(warms))} | {ms(max(warms))} |",
    ]
    args.out.write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(args.out)


if __name__ == "__main__":
    main()
