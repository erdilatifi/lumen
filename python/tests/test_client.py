import httpx
import pytest

from lumen_lab import client
from lumen_lab.client import Lumen


def lumen_with(handler: httpx.MockTransport) -> Lumen:
    lumen = Lumen()
    lumen.http = httpx.Client(base_url="http://test", transport=handler)
    return lumen


def test_waits_out_rate_limit(monkeypatch: pytest.MonkeyPatch) -> None:
    sleeps: list[float] = []
    monkeypatch.setattr(client.time, "sleep", sleeps.append)
    replies = iter([httpx.Response(429, headers={"retry-after": "2"}), httpx.Response(200, json={"ok": True})])
    lumen = lumen_with(httpx.MockTransport(lambda request: next(replies)))
    assert lumen.get("/v1/x") == {"ok": True}
    assert sleeps == [2.0]


def test_gives_up_after_retries(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(client.time, "sleep", lambda seconds: None)
    lumen = lumen_with(httpx.MockTransport(lambda request: httpx.Response(429, text="slow down")))
    with pytest.raises(RuntimeError, match="429"):
        lumen.get("/v1/x")
