from __future__ import annotations

import json
import os
import queue
import re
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
OFFLINE_ENV = "LUMEN_OFFLINE"
MISSING_MODEL = re.compile(r"run `lumen pull ([A-Za-z0-9][A-Za-z0-9._-]*)`")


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
        if shutil.which(configured) is None:
            raise LumenNotFound(f"LUMEN_BIN is {configured!r}, which is not an executable file")
        return configured
    found = shutil.which("lumen")
    if found:
        return found
    raise LumenNotFound(
        f"no lumen binary: not at {bundled}, LUMEN_BIN is not set, and lumen is not on PATH"
    )


def command() -> list[str]:
    return [binary(), "verify", "--stdio"]


def pull_command(model: str) -> list[str]:
    return [binary(), "pull", model]


def _is_offline(offline: bool | None) -> bool:
    if offline is not None:
        return offline
    return os.environ.get(OFFLINE_ENV, "").strip().lower() not in ("", "0", "false", "no")


def _say(line: str) -> None:
    if sys.stderr is not None:
        sys.stderr.write(line)
        sys.stderr.flush()


def _pull(model: str) -> None:
    _say(f"lumen-verify: downloading {model} once; set {OFFLINE_ENV}=1 to forbid downloads\n")
    tail: deque[str] = deque(maxlen=STDERR_LINES)
    with subprocess.Popen(
        pull_command(model),
        stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.PIPE,
        text=True,
        encoding="utf-8",
        errors="replace",
        env={**os.environ, "NO_COLOR": "1"},
    ) as process:
        assert process.stderr is not None
        try:
            for line in process.stderr:
                tail.append(line.rstrip("\n"))
                _say(line)
        except BaseException:
            process.kill()
            raise
    if process.returncode != 0:
        detail = "\n".join(tail)
        raise VerifyError("verify/backend-unavailable", f"`lumen pull {model}` failed:\n{detail}")


class Sidecar:
    def __init__(self, argv: list[str]) -> None:
        self.process = subprocess.Popen(
            argv,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            encoding="utf-8",
            errors="replace",
            bufsize=1,
        )
        self.lines: queue.Queue[str | None] = queue.Queue()
        self.stderr: deque[str] = deque(maxlen=STDERR_LINES)
        threading.Thread(target=self._read_stdout, daemon=True).start()
        self.stderr_reader = threading.Thread(target=self._read_stderr, daemon=True)
        self.stderr_reader.start()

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
            try:
                self.process.stdin.write(json.dumps(request) + "\n")
                self.process.stdin.flush()
            except OSError:
                return None
            line = self.lines.get(timeout=timeout)
        except queue.Empty:
            self.stop()
            raise SidecarTimeout(
                f"no answer from lumen verify --stdio within {timeout} s"
            ) from None
        except BaseException:
            self.stop()
            raise
        if line is None:
            return None
        try:
            reply = json.loads(line)
        except ValueError:
            reply = None
        if not isinstance(reply, dict):
            self.stop()
            raise SidecarFailed(
                f"lumen verify --stdio sent a line that is not a report: {line.strip()[:200]!r}"
            )
        return reply

    def failure(self) -> str:
        self.stop()
        self.stderr_reader.join(timeout=5)
        return "\n".join(self.stderr)

    def stop(self) -> None:
        self.process.kill()
        self.process.wait()


_lock = threading.Lock()
_sidecar: Sidecar | None = None


def _forget_in_child() -> None:
    global _lock, _sidecar
    _lock = threading.Lock()
    _sidecar = None


if hasattr(os, "register_at_fork"):
    os.register_at_fork(after_in_child=_forget_in_child)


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
    offline: bool | None = None,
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
        pulled: set[str] = set()
        while True:
            try:
                return _ask(request, timeout)
            except VerifyError as error:
                found = MISSING_MODEL.search(error.message)
                if error.kind != "verify/backend-unavailable" or found is None:
                    raise
                model = found.group(1)
                if model in pulled or _is_offline(offline):
                    raise
                _pull(model)
                pulled.add(model)
                _discard()


def _discard() -> None:
    global _sidecar
    if _sidecar is not None:
        _sidecar.stop()
        _sidecar = None


def _ask(request: dict[str, Any], timeout: float) -> dict[str, Any]:
    global _sidecar
    restarted = False
    while True:
        if _sidecar is None:
            _sidecar = Sidecar(command())
        reply = _sidecar.ask(request, timeout) if _sidecar.alive() else None
        if reply is None:
            detail = _sidecar.failure()
            _discard()
            if restarted:
                raise SidecarFailed(detail)
            restarted = True
            continue
        error = reply.get("error")
        if isinstance(error, dict):
            raise VerifyError(str(error.get("kind")), str(error.get("message")))
        return reply
