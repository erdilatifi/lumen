import json
import os
import shutil
import subprocess
from pathlib import Path
from typing import Any

from lumen_lab import memcap


def find_binary() -> str:
    explicit = os.environ.get("LUMEN_BIN")
    if explicit:
        return explicit
    root = Path(__file__).resolve().parents[3]
    for candidate in (
        root / "target" / "debug" / "lumen",
        root / "target" / "debug" / "lumen.exe",
        root / "target" / "release" / "lumen",
    ):
        if candidate.exists():
            return str(candidate)
    found = shutil.which("lumen")
    if found:
        return found
    raise FileNotFoundError("set LUMEN_BIN to a lumen binary that has `learn fit` and `learn estimate`")


class LumenCli:
    def __init__(self, binary: str | None = None) -> None:
        self.binary = binary or find_binary()
        self.calls = 0

    def run(self, args: list[str], text: str) -> dict[str, Any]:
        self.calls += 1
        done = subprocess.run(
            [self.binary, *args, "-"], input=text, capture_output=True, text=True, encoding="utf-8", check=False
        )
        if done.returncode in memcap.KILLED:
            raise memcap.OverBudget(f"lumen {' '.join(args)} was killed: it fails the laptop limit")
        if done.returncode != 0:
            raise RuntimeError(f"lumen {' '.join(args)} exited {done.returncode}: {done.stderr.strip()[:400]}")
        result: dict[str, Any] = json.loads(done.stdout)
        return result

    def fit(self, payload: dict[str, Any]) -> dict[str, Any]:
        return self.run(["learn", "fit"], json.dumps(payload))

    def cap(self, items: list[dict[str, Any]]) -> dict[str, Any]:
        return self.run(["learn", "cap"], json.dumps({"items": items}))

    def memory(
        self, entries: list[dict[str, Any]], routes: list[dict[str, Any]], gates: list[list[bool]] | None = None
    ) -> dict[str, Any]:
        return self.run(["learn", "memory"], json.dumps({"entries": entries, "routes": routes, "gates": gates or []}))

    def calibrate(self, calls: list[dict[str, Any]]) -> list[dict[str, Any]]:
        results: list[dict[str, Any]] = self.run(["learn", "calibrate"], json.dumps({"calls": calls}))["results"]
        return results

    def estimate(self, units: list[dict[str, Any]], level: float = 0.95) -> dict[str, Any]:
        text = "\n".join(json.dumps(u) for u in units)
        self.calls += 1
        done = subprocess.run(
            [self.binary, "learn", "estimate", "-", "--level", str(level)],
            input=text,
            capture_output=True,
            text=True,
            encoding="utf-8",
            check=False,
        )
        if done.returncode in memcap.KILLED:
            raise memcap.OverBudget("lumen learn estimate was killed: it fails the laptop limit")
        if done.returncode != 0:
            raise RuntimeError(f"lumen learn estimate exited {done.returncode}: {done.stderr.strip()[:400]}")
        result: dict[str, Any] = json.loads(done.stdout)
        return result
