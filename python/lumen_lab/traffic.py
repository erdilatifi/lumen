import hashlib
import time
from collections.abc import Callable, Mapping, Sequence
from typing import Any

import numpy as np

from lumen_lab.client import Lumen
from lumen_lab.trust import OPTIONS

PAGE = 500


def scores_of(hits: Sequence[Mapping[str, Any]]) -> list[float]:
    reranked = [float(h["rerank_score"]) for h in hits if h.get("rerank_score") is not None]
    dense = [float(h["dense_score"]) for h in hits if h.get("dense_score") is not None]
    return sorted(reranked or dense, reverse=True)


def signals(trace: Mapping[str, Any]) -> dict[str, float]:
    hits = trace.get("hits") or []
    scores = scores_of(hits)
    top = scores[0] if scores else (0.5 if hits else 0.0)
    return {"top_score": top, "gap": top - (scores[1] if len(scores) > 1 else top)}


def row(trace: Mapping[str, Any]) -> dict[str, Any]:
    return {
        "case_id": trace["id"],
        "question": trace["query"],
        "answered": not trace["abstained"],
        "confidence": trace.get("confidence"),
        "signals": signals(trace),
        "stored_top_score": trace.get("top_score"),
        "created_at": trace["created_at"],
    }


def served(client: Lumen, collection_id: str, since_ms: int = 0) -> list[dict[str, Any]]:
    summaries = client.get("/v1/traces", collection=collection_id, limit=PAGE)
    picked = sorted(
        (t for t in summaries if t["kind"] == "answer" and t["origin"] != "eval" and t["created_at"] >= since_ms),
        key=lambda t: (t["created_at"], t["id"]),
    )
    return [row(client.get(f"/v1/traces/{t['id']}")) for t in picked]


def halves(questions: Sequence[str]) -> tuple[list[str], list[str]]:
    keyed = sorted(set(questions), key=lambda q: hashlib.sha256(q.encode()).hexdigest())
    return keyed[::2], keyed[1::2]


def creep(base: Sequence[str], intruders: Sequence[str], n: int, top_share: float, seed: int) -> list[tuple[str, bool]]:
    rng = np.random.default_rng(seed)
    out = []
    for i in range(n):
        intruder = bool(rng.random() < top_share * i / max(n - 1, 1))
        pool = intruders if intruder else base
        out.append((pool[int(rng.integers(len(pool)))], intruder))
    return out


def schedule(n: int, rate: float, seed: int) -> list[float]:
    rng = np.random.default_rng(seed)
    return [float(t) for t in np.cumsum(rng.exponential(1 / rate, n))]


def replay(
    client: Lumen,
    collection: str,
    questions: Sequence[str],
    rate: float,
    seed: int,
    clock: Callable[[], float] = time.monotonic,
    sleep: Callable[[float], None] = time.sleep,
) -> list[float]:
    start = clock()
    lags = []
    for offset, question in zip(schedule(len(questions), rate, seed), questions, strict=True):
        wait = start + offset - clock()
        if wait > 0:
            sleep(wait)
        lags.append(max(0.0, -wait))
        client.post("/v1/query", {"collection": collection, "query": question, **OPTIONS})
    return lags


def now_ms() -> int:
    return int(time.time() * 1000)
