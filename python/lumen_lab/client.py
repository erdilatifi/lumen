import json
import sys
import time
from collections.abc import Iterator
from typing import Any

import httpx

RATE_LIMIT_RETRIES = 30
DROPPED_CONNECTION_RETRIES = 3


class Lumen:
    def __init__(
        self,
        base_url: str = "http://127.0.0.1:7700",
        api_key: str | None = None,
        timeout: float = 60.0,
        rpm: float | None = None,
    ) -> None:
        headers = {"authorization": f"Bearer {api_key}"} if api_key else {}
        self.http = httpx.Client(base_url=base_url, headers=headers, timeout=timeout)
        self.interval = 60.0 / rpm if rpm else 0.0
        self.last_post = 0.0

    def _send(self, method: str, path: str, idempotent: bool, **kwargs: Any) -> httpx.Response:
        for attempt in range(DROPPED_CONNECTION_RETRIES - 1 if idempotent else 0):
            try:
                return self.http.request(method, path, **kwargs)
            except (httpx.ReadError, httpx.RemoteProtocolError):
                time.sleep(2**attempt)
        return self.http.request(method, path, **kwargs)

    def _json(self, method: str, path: str, idempotent: bool = False, **kwargs: Any) -> Any:
        idempotent = idempotent or method in ("GET", "PUT")
        response = self._send(method, path, idempotent, **kwargs)
        for _ in range(RATE_LIMIT_RETRIES):
            if response.status_code != 429:
                break
            time.sleep(float(response.headers.get("retry-after", 1)))
            response = self._send(method, path, idempotent, **kwargs)
        if response.is_error:
            raise RuntimeError(f"{method} {path} -> {response.status_code}: {response.text}")
        return response.json() if response.content else None

    def get(self, path: str, **params: Any) -> Any:
        return self._json("GET", path, params=params)

    def raw(self, path: str, **params: Any) -> bytes:
        response = self.http.get(path, params=params)
        if response.is_error:
            raise RuntimeError(f"GET {path} -> {response.status_code}: {response.text}")
        return response.content

    def post(self, path: str, body: Any, idempotent: bool = False) -> Any:
        time.sleep(max(0.0, self.last_post + self.interval - time.monotonic()))
        self.last_post = time.monotonic()
        return self._json("POST", path, idempotent, json=body)

    def put(self, path: str, body: Any) -> Any:
        return self._json("PUT", path, json=body)

    def retrieve(self, collection: str, query: str, **options: Any) -> dict[str, Any]:
        result: dict[str, Any] = self.post(
            "/v1/retrieve", {"collection": collection, "query": query, **options}, idempotent=True
        )
        return result

    def query_events(self, collection: str, query: str, **options: Any) -> Iterator[dict[str, Any]]:
        body = {"collection": collection, "query": query, "stream": True, **options}
        with self.http.stream("POST", "/v1/query", json=body) as response:
            response.raise_for_status()
            for line in response.iter_lines():
                if line.startswith("data:"):
                    yield json.loads(line[5:])

    def cases(self, eval_set_id: str) -> list[dict[str, Any]]:
        moved = self.post(f"/v1/eval-sets/{eval_set_id}/reanchor", {})
        if moved["exact"] or moved["moved"] or moved["changed"] or moved["stale"]:
            print(
                f"gold spans re-anchored to current text: {moved['exact']} exact, {moved['moved']} moved, "
                f"{moved['changed']} changed, {moved['stale']} stale",
                file=sys.stderr,
            )
        result: list[dict[str, Any]] = self.get(f"/v1/eval-sets/{eval_set_id}/cases")
        return result

    def indexes(self, collection: str) -> list[dict[str, Any]]:
        result: list[dict[str, Any]] = self.get(f"/v1/collections/{collection}/indexes")
        return result
