import hashlib
import json
import math
import re
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import Any

from lumen_lab.paths import ROOT

REWRITE_PREFIX = "You correct one sentence using only the evidence between the markers that carry the code "
CODE = re.compile(re.escape(REWRITE_PREFIX) + r"([0-9a-f]{32})\.")
FIXED_CODE = "LUMENREPLAYCODE"
KINDS = ("draft", "rewrite")


def outside_repository(path: Path) -> Path:
    resolved = path.resolve()
    if resolved.is_relative_to(ROOT.resolve()):
        raise ValueError(f"{resolved} is inside the repository; replies and passages must stay outside git")
    return resolved


@dataclass(frozen=True)
class Request:
    kind: str
    key: str
    code: str | None

    def stored(self, text: str) -> str:
        return text.replace(self.code, FIXED_CODE) if self.code else text

    def replayed(self, text: str) -> str:
        return text.replace(FIXED_CODE, self.code) if self.code else text


def read_request(body: dict[str, Any]) -> Request:
    messages = body["messages"]
    system = "".join(m["content"] for m in messages if m["role"] == "system")
    kind, code = "draft", None
    if system.startswith(REWRITE_PREFIX):
        found = CODE.match(system)
        if found is None:
            raise ValueError("a rewrite request carries no readable code")
        kind, code = "rewrite", found.group(1)
    said = [[m["role"], m["content"].replace(code, FIXED_CODE) if code else m["content"]] for m in messages]
    settings = {k: v for k, v in body.items() if k not in ("messages", "stream")}
    canonical = json.dumps([said, settings], sort_keys=True, ensure_ascii=False, separators=(",", ":"))
    return Request(kind, hashlib.sha256(canonical.encode()).hexdigest(), code)


@dataclass(frozen=True)
class Reply:
    key: str
    kind: str
    text: str
    finish: str
    ms: float
    prompt_tokens: int
    completion_tokens: int


def _reply(row: dict[str, Any]) -> Reply:
    ms = row.get("ms")
    if isinstance(ms, bool) or not isinstance(ms, int | float) or not math.isfinite(ms) or ms < 0:
        raise ValueError(f"stored reply {row.get('key')} has no recorded time")
    if row.get("kind") not in KINDS:
        raise ValueError(f"stored reply {row.get('key')} has an unknown kind")
    return Reply(**row)


class ReplyStore:
    def __init__(self, path: Path) -> None:
        self.path = outside_repository(path)
        self.path.parent.mkdir(parents=True, exist_ok=True)
        self.replies: dict[str, Reply] = {}
        if not self.path.exists():
            return
        raw = self.path.read_bytes()
        whole = raw[: raw.rfind(b"\n") + 1]
        for line in whole.decode().split("\n")[:-1]:
            reply = _reply(json.loads(line))
            if reply.key in self.replies:
                raise ValueError(f"stored reply {reply.key} appears twice")
            self.replies[reply.key] = reply
        if whole != raw:
            self.path.write_bytes(whole)

    def get(self, key: str) -> Reply | None:
        return self.replies.get(key)

    def add(self, reply: Reply) -> None:
        if reply.key in self.replies:
            raise ValueError(f"stored reply {reply.key} would be replaced")
        checked = _reply(asdict(reply))
        with self.path.open("ab") as sink:
            sink.write(json.dumps(asdict(checked), ensure_ascii=False).encode() + b"\n")
        self.replies[reply.key] = checked
