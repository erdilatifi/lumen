from __future__ import annotations

import json
import os
import queue
import shutil
import subprocess
import sys
import threading
from collections import deque
from collections.abc import Sequence
from pathlib import Path
from typing import Any

FORMAT = "lumen-verify/0.1"
STDERR_LINES = 20


class LumenNotFound(RuntimeError):
    pass


class SidecarTimeout(RuntimeError):
    pass


class SidecarFailed(RuntimeError):
    pass


class VerifyError(RuntimeError):
    def __init__(self, kind: str, message: str) -> None:
        super().__init__(f"{kind}: {message}")
        self.kind = kind
        self.message = message


def binary() -> str:
    name = "lumen.exe" if sys.platform == "win32" else "lumen"
    bundled = Path(__file__).parent / "bin" / name
    if bundled.is_file():
        return str(bundled)
    configured = os.environ.get("LUMEN_BIN")
    if configured:
        return configured
    found = shutil.which("lumen")
    if found:
        return found
    raise LumenNotFound(
        f"no lumen binary: not at {bundled}, LUMEN_BIN is not set, and lumen is not on PATH"
    )


def command() -> list[str]:
    return [binary(), "verify", "--stdio"]


class Sidecar:
    def __init__(self, argv: list[str]) -> None:
        self.process = subprocess.Popen(
            argv,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            encoding="utf-8",
            bufsize=1,
        )
        self.lines: queue.Queue[str | None] = queue.Queue()
        self.stderr: deque[str] = deque(maxlen=STDERR_LINES)
        threading.Thread(target=self._read_stdout, daemon=True).start()
        threading.Thread(target=self._read_stderr, daemon=True).start()

    def _read_stdout(self) -> None:
        assert self.process.stdout is not None
        for line in self.process.stdout:
            self.lines.put(line)
        self.lines.put(None)

    def _read_stderr(self) -> None:
        assert self.process.stderr is not None
        for line in self.process.stderr:
            self.stderr.append(line.rstrip("\n"))

    def alive(self) -> bool:
        return self.process.poll() is None

    def ask(self, request: dict[str, Any], timeout: float) -> dict[str, Any] | None:
        assert self.process.stdin is not None
        try:
            self.process.stdin.write(json.dumps(request) + "\n")
            self.process.stdin.flush()
        except OSError:
            return None
        try:
            line = self.lines.get(timeout=timeout)
        except queue.Empty:
            self.stop()
            raise SidecarTimeout(
                f"no answer from lumen verify --stdio within {timeout} s"
            ) from None
        if line is None:
            return None
        reply: dict[str, Any] = json.loads(line)
        return reply

    def failure(self) -> str:
        self.process.wait(timeout=5)
        return "\n".join(self.stderr)

    def stop(self) -> None:
        self.process.kill()
        self.process.wait()


_lock = threading.Lock()
_sidecar: Sidecar | None = None
_restarted = False


def _passages(passages: Sequence[str | dict[str, str]]) -> list[dict[str, str]]:
    return [
        {"id": f"p{i}", "text": p} if isinstance(p, str) else p
        for i, p in enumerate(passages, start=1)
    ]


def check(
    answer: str,
    passages: Sequence[str | dict[str, str]],
    question: str | None = None,
    assurance: str = "standard",
    timeout: float = 300.0,
) -> dict[str, Any]:
    request: dict[str, Any] = {
        "format": FORMAT,
        "answer": answer,
        "passages": _passages(passages),
        "options": {"assurance": assurance},
    }
    if question is not None:
        request["question"] = question
    with _lock:
        return _ask(request, timeout)


def _ask(request: dict[str, Any], timeout: float) -> dict[str, Any]:
    global _sidecar, _restarted
    while True:
        if _sidecar is None:
            _sidecar = Sidecar(command())
        reply = _sidecar.ask(request, timeout) if _sidecar.alive() else None
        if reply is None:
            if _restarted:
                raise SidecarFailed(_sidecar.failure())
            _restarted = True
            _sidecar = Sidecar(command())
            continue
        _restarted = False
        error = reply.get("error")
        if isinstance(error, dict):
            raise VerifyError(str(error.get("kind")), str(error.get("message")))
        return reply
