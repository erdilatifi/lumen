import asyncio
import json
from collections.abc import Sequence
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

import httpx
import numpy as np

from lumen_lab.trust import OPTIONS

QUEUES = ("embed_queue_ms", "rerank_queue_ms", "verify_queue_ms")
STAGES = ("embed_ms", "rerank_ms", "verify_ms", "total_ms", *QUEUES)


@dataclass(frozen=True)
class Shot:
    scheduled_s: float
    latency_ms: float
    status: int
    timings: dict[str, float] = field(default_factory=dict)


def arrivals(rate: float, duration_s: float, seed: int = 7) -> list[float]:
    rng = np.random.default_rng(seed)
    gaps = rng.exponential(1 / rate, size=int(rate * duration_s * 2) + 10)
    times = np.cumsum(gaps)
    return [float(t) for t in times[times < duration_s]]


def timings_of(events: Any) -> dict[str, float]:
    if not isinstance(events, list):
        return {}
    done = next((e for e in events if isinstance(e, dict) and e.get("type") == "done"), {})
    return {k: float(v) for k, v in (done.get("timings") or {}).items() if isinstance(v, int | float)}


async def fire(client: httpx.AsyncClient, start: float, offset: float, body: dict[str, Any], timeout: float) -> Shot:
    loop = asyncio.get_running_loop()
    await asyncio.sleep(max(0.0, start + offset - loop.time()))
    try:
        response = await client.post("/v1/query", json=body, timeout=timeout)
        status = response.status_code
        timings = timings_of(response.json()) if response.is_success else {}
    except httpx.HTTPError:
        status, timings = 0, {}
    return Shot(offset, (loop.time() - start - offset) * 1000, status, timings)


async def run(
    url: str,
    collection: str,
    questions: Sequence[str],
    rate: float,
    duration_s: float,
    seed: int = 7,
    timeout: float = 120.0,
    transport: httpx.AsyncBaseTransport | None = None,
) -> list[Shot]:
    schedule = arrivals(rate, duration_s, seed)
    limits = httpx.Limits(max_connections=None, max_keepalive_connections=64)
    async with httpx.AsyncClient(base_url=url, limits=limits, transport=transport) as client:
        start = asyncio.get_running_loop().time()
        bodies = [
            {"collection": collection, "query": questions[i % len(questions)], **OPTIONS} for i in range(len(schedule))
        ]
        return await asyncio.gather(
            *(fire(client, start, t, b, timeout) for t, b in zip(schedule, bodies, strict=True))
        )


def percentiles(values: Sequence[float]) -> dict[str, float]:
    if not values:
        return {}
    p50, p95, p99 = np.percentile(np.asarray(values, dtype=float), [50, 95, 99])
    return {"p50": float(p50), "p95": float(p95), "p99": float(p99)}


def summary(shots: Sequence[Shot], rate: float, duration_s: float) -> dict[str, Any]:
    ok = [s for s in shots if 200 <= s.status < 300]
    statuses: dict[str, int] = {}
    for s in shots:
        statuses[str(s.status)] = statuses.get(str(s.status), 0) + 1
    return {
        "offered_rps": rate,
        "duration_s": duration_s,
        "sent": len(shots),
        "ok": len(ok),
        "statuses": statuses,
        "latency_ms": percentiles([s.latency_ms for s in ok]),
        "stages_ms": {k: percentiles([s.timings[k] for s in ok if k in s.timings]) for k in STAGES},
    }


def table(results: Sequence[dict[str, Any]]) -> str:
    lines = [
        "| Offered rps | Sent | OK | p50 ms | p95 ms | p99 ms "
        "| Embed queue p95 | Rerank queue p95 | Verify queue p95 |",
        "| --- | --- | --- | --- | --- | --- | --- | --- | --- |",
    ]
    for r in results:
        lat, st = r["latency_ms"], r["stages_ms"]
        queues = " | ".join(f"{st[q].get('p95', float('nan')):.1f}" for q in QUEUES)
        lines.append(
            f"| {r['offered_rps']:g} | {r['sent']} | {r['ok']} | {lat.get('p50', float('nan')):.0f} | "
            f"{lat.get('p95', float('nan')):.0f} | {lat.get('p99', float('nan')):.0f} | {queues} |"
        )
    return "\n".join(lines)


def save(results: Sequence[dict[str, Any]], out: Path) -> None:
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(list(results), indent=2), encoding="utf-8")
