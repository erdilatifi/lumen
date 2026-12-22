import json
import threading
import time
from collections.abc import Callable
from dataclasses import dataclass
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from types import TracebackType
from typing import Any

import httpx

from lumen_lab.repair.store import Reply, ReplyStore, Request, read_request

UPSTREAM_SECONDS = 900
REFUSED = 424
CUT = "length"


@dataclass(frozen=True)
class Call:
    kind: str
    key: str
    ms: float
    prompt_tokens: int
    completion_tokens: int
    replayed: bool
    cut: bool


class ProxyFailure(Exception):
    pass


class ReplayProxy:
    def __init__(self, store: ReplyStore, upstream: str, sleep: Callable[[float], None] = time.sleep) -> None:
        self.store = store
        self.upstream = httpx.Client(base_url=upstream, timeout=UPSTREAM_SECONDS)
        self.sleep = sleep
        self.record_drafts = False
        self.script: dict[str, str] = {}
        self.calls: list[Call] = []
        self.failures: list[str] = []
        self.active = 0
        self.state = threading.Condition()
        self.generating = threading.Lock()
        self.server = ThreadingHTTPServer(("127.0.0.1", 0), self._handler())
        self.server.daemon_threads = True
        self.url = f"http://127.0.0.1:{self.server.server_address[1]}/v1"
        self.thread = threading.Thread(target=self.server.serve_forever, daemon=True)

    def __enter__(self) -> "ReplayProxy":
        self.thread.start()
        return self

    def __exit__(
        self, kind: type[BaseException] | None, error: BaseException | None, trace: TracebackType | None
    ) -> None:
        self.server.shutdown()
        self.server.server_close()
        self.upstream.close()

    def take(self) -> tuple[list[Call], list[str]]:
        with self.state:
            if not self.state.wait_for(lambda: self.active == 0, timeout=UPSTREAM_SECONDS):
                raise RuntimeError("the generator is still busy with an earlier request")
            taken = (self.calls, self.failures)
            self.calls, self.failures = [], []
            return taken

    def answer(self, body: dict[str, Any]) -> Reply:
        try:
            request = read_request(body)
        except (KeyError, TypeError, ValueError) as error:
            raise ProxyFailure("unreadable_request") from error
        with self.generating:
            reply: Reply | None
            if request.kind in self.script:
                reply = Reply(request.key, request.kind, self.script[request.kind], "stop", 0.0, 0, 0)
            else:
                reply = self.store.get(request.key)
            replayed = reply is not None
            if reply is None:
                if request.kind == "draft" and not self.record_drafts:
                    raise ProxyFailure("draft_not_stored")
                reply = self._generate(request, body)
        if replayed and request.kind == "rewrite":
            self.sleep(reply.ms / 1000)
        with self.state:
            self.calls.append(
                Call(
                    reply.kind,
                    reply.key,
                    reply.ms,
                    reply.prompt_tokens,
                    reply.completion_tokens,
                    replayed,
                    reply.finish == CUT,
                )
            )
        return Reply(**{**vars(reply), "text": request.replayed(reply.text)})

    def _generate(self, request: Request, body: dict[str, Any]) -> Reply:
        started = time.monotonic()
        try:
            response = self.upstream.post("chat/completions", json={**body, "stream": False})
            response.raise_for_status()
            value = response.json()
            choice, usage = value["choices"][0], value["usage"]
            text = choice["message"]["content"]
            if not isinstance(text, str):
                raise TypeError("the reply holds no text")
            reply = Reply(
                request.key,
                request.kind,
                request.stored(text),
                str(choice["finish_reason"]),
                (time.monotonic() - started) * 1000,
                int(usage["prompt_tokens"]),
                int(usage["completion_tokens"]),
            )
        except (httpx.HTTPError, KeyError, IndexError, TypeError, ValueError, AttributeError) as error:
            raise ProxyFailure("generator_failed") from error
        if reply.finish not in ("stop", CUT):
            raise ProxyFailure("generator_failed")
        if reply.kind == "draft" and reply.finish == CUT:
            raise ProxyFailure("draft_cut")
        self.store.add(reply)
        return reply

    def _handler(self) -> type[BaseHTTPRequestHandler]:
        proxy = self

        class Handler(BaseHTTPRequestHandler):
            def log_message(self, format: str, *args: Any) -> None:
                return

            def send(self, status: int, kind: str, payload: bytes) -> None:
                self.send_response(status)
                self.send_header("content-type", kind)
                self.send_header("content-length", str(len(payload)))
                self.end_headers()
                self.wfile.write(payload)

            def do_GET(self) -> None:
                self.send(200, "application/json", b'{"object":"list","data":[]}')

            def do_POST(self) -> None:
                with proxy.state:
                    proxy.active += 1
                try:
                    try:
                        body = json.loads(self.rfile.read(int(self.headers["content-length"])))
                        reply = proxy.answer(body)
                    except Exception as error:
                        reason = str(error) if isinstance(error, ProxyFailure) else "proxy_failed"
                        with proxy.state:
                            proxy.failures.append(reason)
                        payload = json.dumps({"error": {"message": reason}}).encode()
                        self.send(REFUSED, "application/json", payload)
                        return
                    self.send(200, "text/event-stream", stream(reply))
                except OSError:
                    self.close_connection = True
                finally:
                    with proxy.state:
                        proxy.active -= 1
                        proxy.state.notify_all()

        return Handler


def stream(reply: Reply) -> bytes:
    events = [
        {"choices": [{"index": 0, "delta": {"content": reply.text}, "finish_reason": None}]},
        {"choices": [{"index": 0, "delta": {}, "finish_reason": reply.finish}]},
    ]
    lines = [f"data: {json.dumps(event, ensure_ascii=False)}\n\n" for event in events]
    return "".join([*lines, "data: [DONE]\n\n"]).encode()
