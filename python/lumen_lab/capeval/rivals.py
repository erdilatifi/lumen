import json
import os
import subprocess
import tempfile
from collections.abc import Callable
from pathlib import Path
from typing import Any

from lumen_lab.paths import ROOT

WORKER = ROOT / "benchmarks" / "capeval" / "worker.py"
TIMEOUT = 5 * 3600

Runner = Callable[[str, dict[str, Any]], dict[str, Any]]

REPEAT = "CAPEVAL_REPEAT_CHECK"
UNCOMPARED = ("versions", "meta", "seconds", "peak_rss_bytes")

repeats: dict[str, bool] = {}


def comparable(reply: dict[str, Any]) -> dict[str, Any]:
    return {k: v for k, v in reply.items() if k not in UNCOMPARED}


class NotRun(Exception):
    def __init__(self, reason: str, detail: str) -> None:
        super().__init__(f"{reason}: {detail}")
        self.reason = reason
        self.detail = detail


def interpreter(group: str) -> str:
    found = os.environ.get(f"CAPEVAL_PY_{group.upper()}")
    if not found:
        raise NotRun("install", f"no interpreter for the {group} rivals (set CAPEVAL_PY_{group.upper()})")
    return found


def environment(task: str) -> dict[str, str]:
    env = {**os.environ, "PIP_NO_INDEX": "1"}
    if task != "devtext":
        env.pop("HF_TOKEN", None)
    return env


def classify(stderr: str) -> str:
    lowered = stderr.lower()
    if "modulenotfounderror" in lowered or "importerror" in lowered:
        return "install"
    if "memoryerror" in lowered or "out of memory" in lowered:
        return "budget"
    return "error"


def last_message(stderr: str) -> str:
    lines = [line.strip() for line in stderr.splitlines() if any(c.isalnum() for c in line)]
    return lines[-1][:200] if lines else "no error output"


class Rival:
    def __init__(self, group: str, timeout: int = TIMEOUT) -> None:
        self.group = group
        self.timeout = timeout

    def __call__(self, task: str, request: dict[str, Any]) -> dict[str, Any]:
        reply = self.once(task, request)
        name = f"{self.group}:{task}"
        if os.environ.get(REPEAT) and task != "devtext" and name not in repeats:
            repeats[name] = comparable(self.once(task, request)) == comparable(reply)
        return reply

    def once(self, task: str, request: dict[str, Any]) -> dict[str, Any]:
        python = interpreter(self.group)
        with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
            source, target = Path(tmp) / "in.json", Path(tmp) / "out.json"
            source.write_text(json.dumps(request), encoding="utf-8")
            try:
                done = subprocess.run(
                    [python, str(WORKER), task, str(source), str(target)],
                    capture_output=True,
                    text=True,
                    encoding="utf-8",
                    errors="replace",
                    timeout=self.timeout,
                    check=False,
                    env=environment(task),
                )
            except subprocess.TimeoutExpired as expired:
                raise NotRun("budget", f"{task} passed {self.timeout}s") from expired
            except FileNotFoundError as missing:
                raise NotRun("install", f"no interpreter at {Path(python).name}") from missing
            if done.returncode != 0:
                if done.returncode in (-9, 137):
                    raise NotRun("budget", f"{task} was killed: it fails the laptop limit")
                raise NotRun(classify(done.stderr), last_message(done.stderr))
            result: dict[str, Any] = json.loads(target.read_text(encoding="utf-8"))
            return result

    def optimise(self, request: dict[str, Any], evaluate: Callable[[dict[str, Any]], float]) -> dict[str, Any]:
        python = interpreter(self.group)
        with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
            source, target = Path(tmp) / "in.json", Path(tmp) / "out.json"
            source.write_text(json.dumps(request), encoding="utf-8")
            process = subprocess.Popen(
                [python, str(WORKER), "optimise", str(source), str(target)],
                stdin=subprocess.PIPE,
                stdout=subprocess.PIPE,
                text=True,
                encoding="utf-8",
                env=environment("optimise"),
            )
            assert process.stdin is not None and process.stdout is not None
            for line in process.stdout:
                if not line.startswith("{"):
                    continue
                value = evaluate(json.loads(line)["knobs"])
                process.stdin.write(json.dumps({"value": value}) + "\n")
                process.stdin.flush()
            if process.wait(timeout=60) != 0:
                raise NotRun("error", "the optimiser exited with an error")
            result: dict[str, Any] = json.loads(target.read_text(encoding="utf-8"))
            return result


def not_run(name: str, error: NotRun) -> dict[str, Any]:
    return {"name": name, "status": f"not run ({error.reason})", "detail": error.detail}
