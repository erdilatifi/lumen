import os
import socket
import sqlite3
import subprocess
import tempfile
import time
from collections.abc import Iterator, Mapping
from contextlib import contextmanager
from pathlib import Path
from typing import Any

import httpx

from lumen_lab import memcap
from lumen_lab.paths import ROOT

READY_SECONDS = 120
MOCK_PORT = 7701
FIXTURE = {
    "cache.md": (
        "# Cache\n\nThe query cache holds 512 entries. An entry expires after 30 seconds. "
        "The cache is cleared when the index changes. Eviction removes the oldest entry first.\n"
    ),
    "server.md": (
        "# Server\n\nThe server listens on port 7700. It accepts at most 64 connections. "
        "A request times out after 10 seconds. The server writes one log line per request.\n"
    ),
    "keys.md": (
        "# Keys\n\nAn API key has one role. An editor key can index documents. A viewer key can only read. "
        "A revoked key stops working at once.\n"
    ),
}


def free_port() -> int:
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return int(sock.getsockname()[1])


class Server:
    def __init__(self, binary: str, data: Path, url: str, env: Mapping[str, str]) -> None:
        self.binary = binary
        self.data = data
        self.url = url
        self.env = dict(env)
        self.client = httpx.Client(base_url=url, timeout=60)

    def request(self, method: str, path: str, body: Any = None, status: int | None = None) -> Any:
        response = self.client.request(method, path, json=body)
        expected = response.status_code == status if status is not None else response.status_code < 300
        if not expected:
            raise AssertionError(f"{method} {path} returned {response.status_code}: {response.text[:300]}")
        try:
            return response.json()
        except ValueError:
            return None

    def cli(self, *args: str) -> str:
        done = subprocess.run(
            [self.binary, "--data-dir", str(self.data), *args],
            capture_output=True,
            text=True,
            encoding="utf-8",
            env=self.env,
            cwd=ROOT,
            check=False,
        )
        if done.returncode in memcap.KILLED:
            raise memcap.OverBudget(f"lumen {' '.join(args)} was killed: it fails the laptop limit")
        if done.returncode != 0:
            raise AssertionError(f"lumen {' '.join(args)} exited {done.returncode}: {done.stderr.strip()[:400]}")
        return done.stdout

    def rows(self, query: str, params: tuple[Any, ...] = ()) -> list[tuple[Any, ...]]:
        connection = sqlite3.connect(self.data / "lumen.db", timeout=30)
        try:
            return connection.execute(query, params).fetchall()
        finally:
            connection.close()


def wait(url: str, process: subprocess.Popen[bytes], log: Path) -> None:
    deadline = time.monotonic() + READY_SECONDS
    while time.monotonic() < deadline:
        if process.poll() is not None:
            raise RuntimeError(f"{log.name}: exited {process.returncode}: {log.read_text(errors='replace')[-600:]}")
        try:
            httpx.get(url, timeout=2)
            return
        except httpx.HTTPError:
            time.sleep(0.2)
    raise RuntimeError(f"{url} did not answer within {READY_SECONDS}s")


@contextmanager
def lumen_server(
    binary: str, extra_env: Mapping[str, str] | None = None, wrapper: tuple[str, ...] = (), ingest: bool = True
) -> Iterator[Server]:
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
        data = Path(tmp) / "data"
        docs = Path(tmp) / "docs"
        docs.mkdir()
        for name, text in FIXTURE.items():
            (docs / name).write_text(text, encoding="utf-8", newline="\n")
        port = free_port()
        env = {
            **os.environ,
            "LUMEN_LLM_PROVIDER": "mock",
            "LUMEN_LEARNING_CONSOLIDATE": "0",
            "LUMEN_VERIFY_OPEN": "1",
            "LUMEN_RATE_PER_MINUTE": "1000000",
            **(extra_env or {}),
        }
        processes: list[subprocess.Popen[bytes]] = []
        watch = memcap.Watch()

        def start(name: str, args: list[str], url: str) -> None:
            log = Path(tmp) / f"{name}.log"
            with log.open("wb") as out:
                process = subprocess.Popen([*wrapper, binary, *args], stdout=out, stderr=out, env=env, cwd=ROOT)
            processes.append(process)
            wait(url, process, log)

        try:
            start("mock", ["mock-llm", "--port", str(MOCK_PORT)], f"http://127.0.0.1:{MOCK_PORT}/v1/models")
            server = Server(binary, data, f"http://127.0.0.1:{port}", env)
            if ingest:
                server.cli("ingest", str(docs), "--collection", "docs")
            start("serve", ["--data-dir", str(data), "serve", "--port", str(port)], f"{server.url}/health")
            yield server
        except Exception as error:
            if watch.kills() or any(process.poll() in memcap.KILLED for process in processes):
                raise memcap.OverBudget("the Lumen server was killed: it fails the laptop limit") from error
            raise
        else:
            if watch.kills() or any(process.poll() in memcap.KILLED for process in processes):
                raise memcap.OverBudget("the Lumen server was killed: it fails the laptop limit")
        finally:
            for process in reversed(processes):
                process.terminate()
                try:
                    process.wait(timeout=20)
                except subprocess.TimeoutExpired:
                    process.kill()
