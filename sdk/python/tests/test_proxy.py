from __future__ import annotations

import json
import threading
from collections.abc import Iterator
from http.server import BaseHTTPRequestHandler, HTTPServer
from types import SimpleNamespace
from typing import Any

import pytest

from lumen_verify import FeedbackError, confirm, dispute, send_feedback, sources, trace_id

Seen = list[dict[str, Any]]


@pytest.fixture
def server() -> Iterator[tuple[str, Seen]]:
    seen: Seen = []

    class Handler(BaseHTTPRequestHandler):
        def do_POST(self) -> None:
            body = json.loads(self.rfile.read(int(self.headers["content-length"])))
            seen.append({"path": self.path, "auth": self.headers["authorization"], "body": body})
            if body["trace_id"] == "missing":
                self.reply(404, {"detail": "trace 'missing' is unknown here"})
            else:
                recorded = [{"claim_id": "c", "verdict": c["verdict"]} for c in body["claims"]]
                self.reply(201, {"trace_id": body["trace_id"], "recorded": recorded})

        def reply(self, status: int, body: dict[str, Any]) -> None:
            raw = json.dumps(body).encode()
            self.send_response(status)
            self.send_header("content-length", str(len(raw)))
            self.end_headers()
            self.wfile.write(raw)

        def log_message(self, *args: Any) -> None:
            pass

    httpd = HTTPServer(("127.0.0.1", 0), Handler)
    threading.Thread(target=httpd.serve_forever, daemon=True).start()
    yield f"http://127.0.0.1:{httpd.server_address[1]}/v1", seen
    httpd.shutdown()


def test_trace_id_reads_a_dict_an_openai_object_and_a_raw_response() -> None:
    lumen = {"trace_id": "t1", "sources": [{"id": "1", "uri": "a.md"}]}
    assert trace_id({"lumen": lumen}) == "t1"
    assert trace_id(SimpleNamespace(model_extra={"lumen": lumen})) == "t1"
    assert trace_id(SimpleNamespace(headers={"x-lumen-trace": "t2"})) == "t2"
    assert trace_id({"choices": []}) is None
    assert sources({"lumen": lumen}) == [{"id": "1", "uri": "a.md"}]
    assert sources({}) == []


def test_feedback_posts_claims_by_index_or_id(server: tuple[str, Seen]) -> None:
    url, seen = server
    reply = send_feedback(
        "t1", {0: "confirm", "claim-9": "dispute"}, base_url=url, token="secret-token"
    )
    assert reply["recorded"][1]["verdict"] == "dispute"
    assert seen[0]["path"] == "/v1/feedback"
    assert seen[0]["auth"] == "Bearer secret-token"
    assert seen[0]["body"] == {
        "trace_id": "t1",
        "claims": [
            {"index": 0, "verdict": "confirm"},
            {"claim_id": "claim-9", "verdict": "dispute"},
        ],
    }


def test_confirm_and_dispute_take_the_reply_itself(server: tuple[str, Seen]) -> None:
    url, seen = server
    reply = {"lumen": {"trace_id": "t7"}}
    confirm(reply, 0, 1, base_url=url, token="k")
    dispute(reply, 2, base_url=url, token="k")
    assert [c["verdict"] for c in seen[0]["body"]["claims"]] == ["confirm", "confirm"]
    assert seen[1]["body"] == {"trace_id": "t7", "claims": [{"index": 2, "verdict": "dispute"}]}


def test_environment_supplies_the_base_url_and_token(
    server: tuple[str, Seen], monkeypatch: pytest.MonkeyPatch
) -> None:
    url, seen = server
    monkeypatch.setenv("OPENAI_BASE_URL", url + "/")
    monkeypatch.setenv("OPENAI_API_KEY", "from-env")
    confirm("t1", 0)
    assert seen[0]["auth"] == "Bearer from-env"


def test_errors_are_raised_with_the_servers_detail(server: tuple[str, Seen]) -> None:
    url, _ = server
    with pytest.raises(FeedbackError) as raised:
        confirm("missing", 0, base_url=url, token="k")
    assert raised.value.status == 404
    assert "unknown here" in raised.value.message


def test_bad_input_is_refused_before_any_request() -> None:
    with pytest.raises(ValueError, match="confirm or dispute"):
        send_feedback("t", {0: "maybe"}, base_url="http://x/v1", token="k")
    with pytest.raises(ValueError, match="no trace id"):
        send_feedback({"choices": []}, {0: "confirm"}, base_url="http://x/v1", token="k")
    with pytest.raises(ValueError, match="OPENAI_BASE_URL"):
        send_feedback("t", {0: "confirm"})
