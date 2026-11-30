import json
import os
import secrets
import socket
import subprocess
import time
import urllib.request
from collections.abc import Iterator
from pathlib import Path
from typing import Any

import pytest
from openai import OpenAI

ROOT = Path(__file__).resolve().parents[2]
PASSAGE = "The Eiffel Tower is 330 metres tall."
NOISE = "Bananas grow on the moon in purple clusters."
UPSTREAM_KEY = "upstream-" + "k" * 24


def binary() -> Path | None:
    named = os.environ.get("LUMEN_BIN")
    candidates = [Path(named)] if named else []
    for profile in ("debug", "release"):
        for name in ("lumen", "lumen.exe"):
            candidates.append(ROOT / "target" / profile / name)
    return next((c for c in candidates if c.is_file()), None)


LUMEN = binary()
pytestmark = pytest.mark.skipif(LUMEN is None, reason="no built lumen binary; run `cargo build -p lumen-cli` first")


def free_port() -> int:
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return int(s.getsockname()[1])


def ready(port: int, process: subprocess.Popen[bytes]) -> None:
    deadline = time.monotonic() + 30
    while time.monotonic() < deadline:
        assert process.poll() is None, process.stderr.read().decode() if process.stderr else ""
        try:
            socket.create_connection(("127.0.0.1", port), timeout=0.2).close()
            return
        except OSError:
            time.sleep(0.1)
    raise TimeoutError(f"nothing listened on {port}")


@pytest.fixture
def env(tmp_path: Path) -> Iterator[dict[str, str]]:
    token = secrets.token_hex(24)
    shared = {
        **os.environ,
        "LUMEN_DATA_DIR": str(tmp_path / "data"),
        "LUMEN_PROXY_TOKEN": token,
        "OPENAI_API_KEY": token,
        "LUMEN_UPSTREAM_API_KEY": UPSTREAM_KEY,
    }
    shared.pop("LUMEN_HOST", None)
    yield shared


def start(args: list[str], env: dict[str, str], port: int) -> subprocess.Popen[bytes]:
    assert LUMEN is not None
    process = subprocess.Popen(
        [str(LUMEN), *args, "--port", str(port)],
        cwd=ROOT,
        env=env,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.PIPE,
    )
    ready(port, process)
    return process


@pytest.fixture
def mock(env: dict[str, str], tmp_path: Path) -> Iterator[int]:
    reply = tmp_path / "reply.txt"
    reply.write_text(f"{PASSAGE} {NOISE}", encoding="utf-8")
    port = free_port()
    process = start(["mock-llm", "--reply-file", str(reply), "--delay-ms", "0"], env, port)
    yield port
    process.kill()
    process.wait()


def proxy(env: dict[str, str], upstream: int, mode: str) -> tuple[subprocess.Popen[bytes], OpenAI]:
    port = free_port()
    process = start(
        ["proxy", "--upstream", f"http://127.0.0.1:{upstream}/v1", "--mode", mode, "--assurance", "exact"],
        env,
        port,
    )
    client = OpenAI(base_url=f"http://127.0.0.1:{port}/v1", api_key=env["OPENAI_API_KEY"], max_retries=0)
    return process, client


def messages() -> Any:
    return [
        {"role": "system", "content": PASSAGE},
        {"role": "user", "content": "How tall is the Eiffel Tower?"},
    ]


def received(upstream: int) -> list[str]:
    with urllib.request.urlopen(f"http://127.0.0.1:{upstream}/mock/received") as response:
        return list(json.load(response)["authorization"])


@pytest.mark.parametrize("mode", ["filter", "annotate"])
def test_openai_sdk_through_proxy(env: dict[str, str], mock: int, mode: str) -> None:
    process, client = proxy(env, mock, mode)
    try:
        completion = client.chat.completions.create(model="m", messages=messages())
        content = completion.choices[0].message.content or ""
        lumen = (completion.model_extra or {})["lumen"]
        expected = PASSAGE if mode == "filter" else f"{PASSAGE} {NOISE}"
        assert content.startswith(expected), content
        assert lumen["status"] == "verified", lumen

        chunks = list(client.chat.completions.create(model="m", messages=messages(), stream=True))
        text = "".join(c.choices[0].delta.content or "" for c in chunks if c.choices)
        assert text.startswith(expected), text
        assert chunks[0].choices[0].delta.role == "assistant"
        finishes = [i for i, c in enumerate(chunks) if c.choices and c.choices[0].finish_reason]
        verdicts = [i for i, c in enumerate(chunks) if (c.model_extra or {}).get("lumen")]
        assert len(finishes) == 1 and len(verdicts) == 1, chunks
        texts = [i for i, c in enumerate(chunks) if c.choices and c.choices[0].delta.content]
        assert max(texts) < finishes[0], chunks
        streamed = (chunks[verdicts[0]].model_extra or {})["lumen"]
        assert streamed["status"] == lumen["status"], streamed
    finally:
        process.kill()
        process.wait()

    seen = received(mock)
    assert seen == [f"Bearer {UPSTREAM_KEY}"] * 2, seen
    assert all(env["LUMEN_PROXY_TOKEN"] not in h for h in seen)
