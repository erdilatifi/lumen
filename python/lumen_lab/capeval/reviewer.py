import re
from collections.abc import Callable
from typing import Any

import httpx

from lumen_lab.capeval.server import Server

KEY = re.compile(r"\b[A-Za-z0-9]{2,8}_[A-Za-z0-9_-]{16,}\b")


def create_key(server: Server, name: str, role: str) -> str:
    out = server.cli("key", "create", name, "--role", role, "--groups", "*")
    found = KEY.search(out)
    if not found:
        raise AssertionError("key create printed no key")
    return found.group(0)


def client_for(server: Server, key: str) -> Server:
    other = Server(server.binary, server.data, server.url, server.env)
    other.client = httpx.Client(base_url=server.url, timeout=60, headers={"authorization": f"Bearer {key}"})
    return other


def next_item(reviewer: Server) -> dict[str, Any] | None:
    item: dict[str, Any] | None = reviewer.request("GET", "/v1/review/next")["item"]
    return item


def control_truth(server: Server, item_id: str) -> str | None:
    rows = server.rows("SELECT control_truth FROM review_items WHERE id = ?", (item_id,))
    return rows[0][0] if rows else None


def review(
    server: Server, reviewer: Server, limit: int, natural: Callable[[dict[str, Any]], str], oracle: bool = True
) -> list[dict[str, Any]]:
    served: list[dict[str, Any]] = []
    while len(served) < limit:
        item = next_item(reviewer)
        if item is None:
            break
        truth = control_truth(server, item["id"]) if oracle else None
        label = truth if truth in ("supported", "unsupported") else natural(item)
        reviewer.request(
            "POST", f"/v1/review/{item['id']}/label", {"label": label, "evidence_shown": "yes", "seconds": 1.0}
        )
        served.append(item)
    return served
