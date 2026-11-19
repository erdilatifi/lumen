from typing import Any, cast

from lumen_lab import traffic
from lumen_lab.client import Lumen


def hit(dense: float | None, rerank: float | None = None) -> dict[str, Any]:
    return {"dense_score": dense, "rerank_score": rerank}


def test_signals_follow_the_server_rule_rerank_first_then_dense() -> None:
    assert traffic.signals({"hits": [hit(0.4), hit(0.9), hit(0.7)]}) == {"top_score": 0.9, "gap": 0.9 - 0.7}
    assert traffic.signals({"hits": [hit(0.9, 0.2), hit(0.1, 0.6)]})["top_score"] == 0.6
    assert traffic.signals({"hits": [hit(None)]}) == {"top_score": 0.5, "gap": 0.0}
    assert traffic.signals({"hits": []}) == {"top_score": 0.0, "gap": 0.0}


class Server:
    def __init__(self, summaries: list[dict[str, Any]]) -> None:
        self.summaries = summaries
        self.asked: list[str] = []

    def get(self, path: str, **params: Any) -> Any:
        if path == "/v1/traces":
            return self.summaries
        found = next(t for t in self.summaries if path.endswith(t["id"]))
        return {**found, "hits": [hit(0.8), hit(0.5)]}

    def post(self, path: str, body: dict[str, Any]) -> Any:
        self.asked.append(body["query"])
        return {}


def summary(id: str, at: int, kind: str = "answer", origin: str = "api") -> dict[str, Any]:
    return {
        "id": id,
        "kind": kind,
        "origin": origin,
        "query": id,
        "abstained": id == "b",
        "confidence": 0.5,
        "top_score": 0.8,
        "created_at": at,
    }


def test_served_keeps_answers_since_a_time_in_arrival_order() -> None:
    server = Server(
        [
            summary("c", 30),
            summary("a", 10),
            summary("b", 20),
            summary("r", 25, kind="retrieve"),
            summary("e", 26, origin="eval"),
            summary("old", 5),
        ]
    )
    rows = traffic.served(cast(Lumen, server), "col", since_ms=10)
    assert [r["question"] for r in rows] == ["a", "b", "c"]
    assert [r["answered"] for r in rows] == [True, False, True]
    assert rows[0]["signals"]["gap"] == 0.8 - 0.5


def test_creep_starts_clean_and_grows_towards_the_top_share() -> None:
    stream = traffic.creep(["r1", "r2"], ["m1"], n=400, top_share=0.8, seed=3)
    first, last = stream[:100], stream[-100:]
    assert not stream[0][1]
    assert sum(i for _, i in first) < 25 < sum(i for _, i in last)
    assert all((q == "m1") == intruder for q, intruder in stream)


def test_replay_sends_in_order_on_the_schedule_and_reports_lag() -> None:
    now = [0.0]
    server = Server([])

    def sleep(seconds: float) -> None:
        now[0] += seconds

    lags = traffic.replay(
        cast(Lumen, server), "col", ["q1", "q2", "q3"], rate=2.0, seed=1, clock=lambda: now[0], sleep=sleep
    )
    assert server.asked == ["q1", "q2", "q3"]
    assert now[0] == traffic.schedule(3, 2.0, 1)[-1]
    assert lags == [0.0, 0.0, 0.0]


def test_halves_split_distinct_questions_without_overlap() -> None:
    a, b = traffic.halves(["x", "y", "z", "x", "w"])
    assert set(a) | set(b) == {"w", "x", "y", "z"} and not set(a) & set(b)
