import httpx
import pytest

from lumen_lab import client
from lumen_lab.client import Lumen


def lumen_with(handler: httpx.MockTransport) -> Lumen:
    lumen = Lumen()
    lumen.http = httpx.Client(base_url="http://test", transport=handler)
    return lumen


def test_sends_the_key_from_lumen_key(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("LUMEN_KEY", "lmn_test")
    assert Lumen().http.headers["authorization"] == "Bearer lmn_test"
    assert Lumen(api_key="lmn_given").http.headers["authorization"] == "Bearer lmn_given"
    monkeypatch.delenv("LUMEN_KEY")
    assert "authorization" not in Lumen().http.headers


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


def test_cases_reanchors_before_reading(capsys: pytest.CaptureFixture[str]) -> None:
    calls: list[str] = []

    def handle(request: httpx.Request) -> httpx.Response:
        calls.append(f"{request.method} {request.url.path}")
        if request.method == "POST":
            return httpx.Response(200, json={"current": 3, "exact": 1, "moved": 1, "changed": 0, "stale": 0})
        return httpx.Response(200, json=[{"id": "c1"}])

    assert lumen_with(httpx.MockTransport(handle)).cases("s1") == [{"id": "c1"}]
    assert calls == ["POST /v1/eval-sets/s1/reanchor", "GET /v1/eval-sets/s1/cases"]
    assert "1 exact, 1 moved, 0 changed, 0 stale" in capsys.readouterr().err


def test_cases_is_quiet_when_nothing_moved(capsys: pytest.CaptureFixture[str]) -> None:
    def handle(request: httpx.Request) -> httpx.Response:
        if request.method == "POST":
            return httpx.Response(200, json={"current": 2, "exact": 0, "moved": 0, "changed": 0, "stale": 0})
        return httpx.Response(200, json=[])

    assert lumen_with(httpx.MockTransport(handle)).cases("s1") == []
    assert capsys.readouterr().err == ""


def flaky(failures: int, error: type[httpx.TransportError]) -> httpx.MockTransport:
    calls = {"n": 0}

    def handle(request: httpx.Request) -> httpx.Response:
        calls["n"] += 1
        if calls["n"] <= failures:
            raise error("connection aborted", request=request)
        return httpx.Response(200, json={"hits": []})

    return httpx.MockTransport(handle)


def test_retrieve_survives_a_dropped_connection(monkeypatch: pytest.MonkeyPatch) -> None:
    sleeps: list[float] = []
    monkeypatch.setattr(client.time, "sleep", sleeps.append)
    assert lumen_with(flaky(2, httpx.ReadError)).retrieve("docs", "q") == {"hits": []}
    assert sleeps[-2:] == [1, 2]


def test_retrieve_gives_up_after_repeated_drops(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(client.time, "sleep", lambda seconds: None)
    with pytest.raises(httpx.ReadError):
        lumen_with(flaky(3, httpx.ReadError)).retrieve("docs", "q")


def test_plain_post_is_not_retried(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(client.time, "sleep", lambda seconds: None)
    with pytest.raises(httpx.RemoteProtocolError):
        lumen_with(flaky(1, httpx.RemoteProtocolError)).post("/v1/eval-sets", {})
