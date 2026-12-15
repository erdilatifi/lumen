from __future__ import annotations

import json
import os
import urllib.error
import urllib.request
from collections.abc import Mapping, Sequence
from typing import Any, Union

Claim = Union[int, str]
Verdicts = Union[Mapping[Claim, str], Sequence[tuple[Claim, str]]]

TRACE_HEADER = "x-lumen-trace"
COLLECTIONS_HEADER = "x-lumen-collections"


class FeedbackError(Exception):
    def __init__(self, status: int, message: str) -> None:
        super().__init__(f"HTTP {status}: {message}")
        self.status = status
        self.message = message


def _lumen_field(response: Any) -> Any:
    if isinstance(response, Mapping):
        return response.get("lumen")
    extra = getattr(response, "model_extra", None)
    if isinstance(extra, Mapping) and "lumen" in extra:
        return extra["lumen"]
    return getattr(response, "lumen", None)


def trace_id(response: Any) -> str | None:
    headers = getattr(response, "headers", None)
    if headers is not None and not isinstance(response, Mapping):
        value = headers.get(TRACE_HEADER)
        if value:
            return str(value)
    lumen = _lumen_field(response)
    if isinstance(lumen, Mapping) and lumen.get("trace_id"):
        return str(lumen["trace_id"])
    return None


def sources(response: Any) -> list[dict[str, Any]]:
    lumen = _lumen_field(response)
    found = lumen.get("sources") if isinstance(lumen, Mapping) else None
    return [dict(s) for s in found] if isinstance(found, list) else []


def _pairs(verdicts: Verdicts) -> list[tuple[Claim, str]]:
    return list(verdicts.items()) if isinstance(verdicts, Mapping) else list(verdicts)


def send_feedback(
    trace: Any,
    verdicts: Verdicts,
    *,
    base_url: str | None = None,
    token: str | None = None,
    timeout: float = 10.0,
) -> dict[str, Any]:
    trace_value = trace if isinstance(trace, str) else trace_id(trace)
    if not trace_value:
        raise ValueError("no trace id: pass the id or a reply that carried X-Lumen-Trace")
    claims: list[dict[str, Any]] = []
    for claim, verdict in _pairs(verdicts):
        if verdict not in ("confirm", "dispute"):
            raise ValueError(f"verdict must be confirm or dispute, not {verdict!r}")
        key = "index" if isinstance(claim, int) else "claim_id"
        claims.append({key: claim, "verdict": verdict})
    root = (base_url or os.environ.get("OPENAI_BASE_URL") or "").rstrip("/")
    secret = token or os.environ.get("OPENAI_API_KEY")
    if not root or not secret:
        raise ValueError("base_url and token are needed, or OPENAI_BASE_URL and OPENAI_API_KEY")
    request = urllib.request.Request(
        f"{root}/feedback",
        data=json.dumps({"trace_id": trace_value, "claims": claims}).encode(),
        headers={"content-type": "application/json", "authorization": f"Bearer {secret}"},
        method="POST",
    )
    try:
        with urllib.request.urlopen(request, timeout=timeout) as reply:
            body: dict[str, Any] = json.loads(reply.read())
            return body
    except urllib.error.HTTPError as error:
        raise FeedbackError(error.code, _detail(error)) from None


def _detail(error: urllib.error.HTTPError) -> str:
    raw = error.read().decode("utf-8", "replace")
    try:
        parsed = json.loads(raw)
    except ValueError:
        return raw
    if isinstance(parsed, Mapping):
        return str(parsed.get("detail") or parsed.get("title") or raw)
    return raw


def confirm(trace: Any, *claims: Claim, **options: Any) -> dict[str, Any]:
    return send_feedback(trace, [(c, "confirm") for c in claims], **options)


def dispute(trace: Any, *claims: Claim, **options: Any) -> dict[str, Any]:
    return send_feedback(trace, [(c, "dispute") for c in claims], **options)
