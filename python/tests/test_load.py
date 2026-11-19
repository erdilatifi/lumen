import asyncio
import itertools
import json

import httpx

from lumen_lab import load


def test_arrivals_follow_the_offered_rate() -> None:
    times = load.arrivals(rate=50, duration_s=20, seed=1)
    assert all(a < b for a, b in itertools.pairwise(times))
    assert 900 < len(times) < 1100
    assert times[-1] < 20


def test_open_loop_latency_counts_from_the_scheduled_time() -> None:
    seen: list[dict[str, object]] = []

    async def handler(request: httpx.Request) -> httpx.Response:
        seen.append(json.loads(request.content))
        await asyncio.sleep(0.05)
        done = {"type": "done", "timings": {"total_ms": 50.0, "embed_queue_ms": 3.0}}
        return httpx.Response(200, json=[done])

    shots = asyncio.run(
        load.run("http://test", "docs", ["q1", "q2"], rate=40, duration_s=1, transport=httpx.MockTransport(handler))
    )
    assert len(shots) == len(seen) > 10
    assert {b["query"] for b in seen} == {"q1", "q2"}
    assert all(s.latency_ms >= 50 for s in shots)
    report = load.summary(shots, 40, 1)
    assert report["ok"] == len(shots)
    assert report["stages_ms"]["embed_queue_ms"]["p95"] == 3.0
    assert "Embed queue p95" in load.table([report])


def test_failures_are_counted_not_timed() -> None:
    shots = [load.Shot(0.0, 10.0, 200, {}), load.Shot(0.1, 5.0, 429, {}), load.Shot(0.2, 1.0, 0, {})]
    report = load.summary(shots, 3, 1)
    assert report["ok"] == 1
    assert report["statuses"] == {"200": 1, "429": 1, "0": 1}
    assert report["latency_ms"]["p50"] == 10.0
