import hashlib
import json
import os
import time
from dataclasses import dataclass
from pathlib import Path
from typing import Any
from urllib.parse import urlparse

import httpx
import yaml

from lumen_lab.paths import ROOT, RUNS

LOOPBACK = {"localhost", "127.0.0.1", "::1"}


def load_env(path: Path = ROOT / ".env") -> None:
    if not path.exists():
        return
    for line in path.read_text(encoding="utf-8").splitlines():
        key, sep, value = line.partition("=")
        if sep and not line.lstrip().startswith("#") and key.strip() not in os.environ:
            os.environ[key.strip()] = value.strip().rstrip(";").rstrip().strip("\"'")


@dataclass(frozen=True)
class Provider:
    name: str
    base_url: str
    model: str
    api_key_env: str | None = None
    local: bool | None = None
    kind: str = "openai"

    @property
    def is_local(self) -> bool:
        return bool(self.local) or (urlparse(self.base_url).hostname or "") in LOOPBACK

    @property
    def api_key(self) -> str | None:
        return os.environ.get(self.api_key_env) if self.api_key_env else None


def providers(path: Path = ROOT / "configs" / "providers.yaml") -> dict[str, Provider]:
    raw = yaml.safe_load(path.read_text(encoding="utf-8"))["providers"]
    keys = Provider.__dataclass_fields__.keys()
    return {p["name"]: Provider(**{k: v for k, v in p.items() if k in keys}) for p in raw}


class Llm:
    def __init__(self, provider: Provider, rpm: float = 20.0, cache_dir: Path = RUNS / "llm-cache") -> None:
        if provider.kind != "openai":
            raise ValueError(
                f"{provider.name} is kind {provider.kind}; the lab client speaks only OpenAI-compatible APIs"
            )
        load_env()
        if provider.api_key_env and not provider.api_key:
            raise RuntimeError(f"{provider.api_key_env} is not set; add it to .env")
        self.provider = provider
        self.interval = 60.0 / rpm
        self.last = 0.0
        self.cache_dir = cache_dir
        self.calls = 0
        headers = {"authorization": f"Bearer {provider.api_key}"} if provider.api_key else {}
        self.http = httpx.Client(base_url=provider.base_url, headers=headers, timeout=120.0)

    def _key(self, messages: list[dict[str, str]], temperature: float) -> Path:
        blob = json.dumps([self.provider.model, messages, temperature], sort_keys=True).encode()
        return self.cache_dir / f"{hashlib.sha256(blob).hexdigest()}.json"

    def chat(self, messages: list[dict[str, str]], temperature: float = 0.2, max_tokens: int = 600) -> str:
        cached = self._key(messages, temperature)
        if cached.exists():
            content: str = json.loads(cached.read_text(encoding="utf-8"))["content"]
            if content.strip():
                return content
        body: dict[str, Any] = {
            "model": self.provider.model,
            "messages": messages,
            "temperature": temperature,
            "max_tokens": max_tokens,
        }
        for attempt in range(6):
            time.sleep(max(0.0, self.last + self.interval - time.monotonic()))
            self.last = time.monotonic()
            response = self.http.post("/chat/completions", json=body)
            if response.status_code in (429, 500, 502, 503, 504):
                time.sleep(float(response.headers.get("retry-after", 2**attempt)))
                continue
            response.raise_for_status()
            self.calls += 1
            choice = response.json()["choices"][0]
            content = choice["message"]["content"] or ""
            if content.strip() and choice.get("finish_reason") != "length":
                cached.parent.mkdir(parents=True, exist_ok=True)
                cached.write_text(json.dumps({"content": content}), encoding="utf-8")
            return content
        raise RuntimeError(f"{self.provider.name}: gave up after retries")


def parse_json(text: str) -> Any:
    start, end = text.find("{"), text.rfind("}")
    if start < 0 or end <= start:
        raise ValueError("no JSON object in response")
    return json.loads(text[start : end + 1])
