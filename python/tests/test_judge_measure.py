import json
import sys
import threading
from collections.abc import Iterator
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path
from typing import Any, ClassVar

import pytest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "benchmarks" / "aggrefact"))

import judge_measure as jm  # noqa: E402

SHA = "p" * 64


def sentence(score: float, verdict: str = "unsupported", reasons: tuple[str, ...] = ()) -> dict[str, Any]:
    return {"score": score, "verdict": verdict, "reasons": list(reasons)}


def claim(i: int, label: int, *sentences: dict[str, Any], subset: str = "Wice") -> dict[str, Any]:
    return {"i": i, "subset": subset, "label": label, "claim_chars": 5, "entry": {"sentences": list(sentences)}}


def reply(key: str, number: int = 0, model: str = "qwen3-4b", **fields: Any) -> dict[str, Any]:
    base = {"format": jm.LEDGER_FORMAT, "model": model, "prompt": SHA, "claim": key, "sentence": number}
    return {**base, "broken": None, "ms": 10, "opinion": "supported", "confidence": 1.0, "cause": "judge", **fields}


def test_practice_is_dev_a_without_ragtruth_and_has_the_registered_calls() -> None:
    rows = jm.practice_rows(jm.judge_power.SHARDS)
    assert len(rows) == 5150
    assert "RAGTruth" not in {r["subset"] for r in rows}
    assert len({r["subset"] for r in rows}) == 10
    assert len(jm.items(rows)) == 2551
    second = jm.keep.dev_b(jm.judge_power.load(jm.judge_power.SHARDS))
    assert len(rows) + int(second.sum()) + sum(
        1
        for r, b in zip(jm.judge_power.load(jm.judge_power.SHARDS), second, strict=True)
        if not b and r["subset"] == "RAGTruth"
    ) == len(second)


def test_only_open_sentences_are_sent() -> None:
    row = claim(
        0,
        1,
        sentence(0.05),
        sentence(0.049),
        sentence(0.99, "supported"),
        sentence(0.5, "unsupported", ("number_mismatch",)),
        sentence(0.5, "unsupported", ("not_checkable",)),
        sentence(0.98, "supported"),
    )
    assert [i.sentence for i in jm.items([row])] == [0, 5]


def test_broken_calls_are_tried_three_times_and_answers_once() -> None:
    wanted = [jm.Item("Wice:0", 0, "Wice", 0), jm.Item("Wice:1", 0, "Wice", 1)]
    broken = [reply("Wice:0", broken="timeout", ms=n) for n in range(2)]
    rows = [*broken, reply("Wice:1")]
    assert jm.pending(wanted, rows, "qwen3-4b", SHA) == wanted[:1]
    assert jm.pending(wanted, rows, "qwen3-8b", SHA) == wanted
    rows.append(reply("Wice:0", broken="timeout", ms=3))
    assert jm.pending(wanted, rows, "qwen3-4b", SHA) == []
    state = jm.progress(wanted, rows, ["qwen3-4b"], SHA)["qwen3-4b"]
    assert (state["open"], state["broken"], state["broken_share"]) == (0, 1, 0.5)


def test_an_answer_to_another_prompt_stops_the_run() -> None:
    with pytest.raises(SystemExit, match="another prompt"):
        jm.answers([reply("Wice:0", prompt="q" * 64)], "qwen3-4b", SHA)


def test_a_job_takes_at_most_150_calls() -> None:
    wanted = [jm.Item(f"Wice:{n}", 0, "Wice", n) for n in range(301)]
    jobs = jm.plan(wanted, [], ["qwen3-4b"], SHA)
    assert jobs == [{"model": "qwen3-4b", "part": n} for n in range(3)]
    parts = [jm.job(wanted, j["part"]) for j in jobs]
    assert [len(p) for p in parts] == [150, 150, 1]
    assert [i for p in parts for i in p] == wanted


def test_the_second_look_changes_only_sentences_inside_the_band() -> None:
    row = claim(0, 1, sentence(0.4), sentence(0.995, "supported"), sentence(0.5, "x", ("not_checkable",)))
    found = {("Wice:0", 0): reply("Wice:0", confidence=0.7)}
    assert jm.local(row) == 0
    assert jm.second_look(row, found, (0.05, 0.99), 0.7) == 1
    assert jm.second_look(row, found, (0.05, 0.99), 0.8) == 0
    assert jm.second_look(row, found, (0.4, 0.99), 0.0) == 1
    assert jm.second_look(row, found, (0.41, 0.99), 0.0) == 0
    assert jm.second_look(row, {}, (0.05, 0.99), 0.0) == 0
    refused = claim(0, 1, sentence(0.4, "unsupported", ("number_mismatch",)))
    assert jm.second_look(refused, found, (0.05, 0.99), 0.0) == 0
    assert jm.second_look(claim(0, 0, sentence(0.5, "x", ("not_checkable",))), {}, (0.05, 0.99), 0.0) == 0


def test_minicheck_counts_by_probability_and_rule() -> None:
    assert jm.judged({"probability": 0.6, "rule": None}, 0.6)
    assert not jm.judged({"probability": 0.6, "rule": None}, 0.65)
    assert not jm.judged({"probability": 0.9, "rule": "word_swap"}, 0.05)
    assert not jm.judged(reply("Wice:0", opinion="uncertain", confidence=None), 0.0)
    assert jm.MINICHECK_CUTS[0] == 0.05 and jm.MINICHECK_CUTS[-1] == 0.95 and len(jm.MINICHECK_CUTS) == 19


def option(bacc: float, sent: float, band: list[float], cut: float) -> dict[str, Any]:
    return {"bacc": bacc, "claims_sent": sent, "band": band, "cut": cut}


def test_ties_go_to_fewer_claims_then_a_narrower_band_then_a_lower_cut() -> None:
    options = [
        option(0.7, 0.3, [0.1, 0.9], 0.5),
        option(0.7, 0.2, [0.05, 0.99], 0.5),
        option(0.7, 0.2, [0.1, 0.95], 0.6),
        option(0.7, 0.2, [0.1, 0.95], 0.5),
        option(0.6, 0.1, [0.1, 0.9], 0.0),
    ]
    assert jm.best(options) == options[3]


def test_a_band_that_sends_too_many_claims_is_dropped() -> None:
    rows = [claim(n, n % 2, sentence(0.07 if n < 5 else 0.001)) for n in range(10)]
    assert {o["band"][0] for o in jm.combinations(rows, {}, (0.0,))} == {0.1, 0.15, 0.2, 0.3}


def scored() -> list[dict[str, Any]]:
    rows = [claim(n, n % 2, sentence(0.4 if n < 4 else 0.001)) for n in range(10)]
    return rows


def test_the_smaller_model_wins_a_tie_and_a_gain_opens_the_scored_run() -> None:
    rows = scored()
    ledger = [
        reply(f"Wice:{n}", model=m, opinion="supported" if n % 2 else "unsupported") for n in range(4) for m in jm.QWEN
    ]
    state = jm.progress(jm.items(rows), ledger, list(jm.QWEN), SHA)
    result = jm.fit(rows, state, ledger, SHA)
    assert result["judge"] == "qwen3-4b"
    assert result["gain"] == pytest.approx(0.2)
    assert result["scored_run"] is True
    assert result["scope"] == "ten subsets, without RAGTruth"


def test_no_gain_means_no_scored_run() -> None:
    rows = scored()
    ledger = [reply(f"Wice:{n}", opinion="unsupported") for n in range(4)]
    state = jm.progress(jm.items(rows), ledger, ["qwen3-4b"], SHA)
    result = jm.fit(rows, state, ledger, SHA)
    assert result["gain"] == 0
    assert result["scored_run"] is False


def test_a_model_with_too_many_broken_calls_is_dropped() -> None:
    rows = scored()
    ledger = [reply("Wice:0", broken="timeout", ms=n) for n in range(3)]
    ledger += [reply(f"Wice:{n}") for n in range(1, 4)]
    state = jm.progress(jm.items(rows), ledger, ["qwen3-4b"], SHA)
    result = jm.fit(rows, state, ledger, SHA)
    assert "dropped" in result["models"]["qwen3-4b"]
    assert result["judge"] is None


def test_a_changed_split_into_sentences_stops_the_run() -> None:
    row = claim(0, 1, sentence(0.4), sentence(0.4, "x", ("not_checkable",)))
    jm.match(row, [{"claim": "a"}, None])
    for asks in ([{"claim": "a"}], [{"claim": "a"}, {"claim": "b"}]):
        with pytest.raises(SystemExit):
            jm.match(row, asks)


def test_a_dataset_row_that_changed_stops_the_run() -> None:
    row = claim(0, 1, sentence(0.4))
    assert jm.texts([row], lambda _: [{"doc": "d", "claim": "abcde", "label": 1}]) == {"Wice:0": ("d", "abcde")}
    for source in ({"doc": "d", "claim": "abcde", "label": 0}, {"doc": "d", "claim": "abcd", "label": 1}):
        with pytest.raises(SystemExit):
            jm.texts([row], lambda _, source=source: [source])


class FakeSteps:
    def __call__(self, op: str, **fields: Any) -> Any:
        if op == "ask":
            return [{"claim": "secret claim", "user": "secret passage", "cut": False}]
        if op == "refusal":
            return None
        return {
            "opinion": "supported",
            "cause": "judge",
            "confidence": 0.9,
            "quote": {"passage": "p1", "start": 0, "end": 14},
        }


def run_one(tmp_path: Path, judge: jm.Judge) -> str:
    row = claim(0, 1, sentence(0.4))
    out = tmp_path / "ledger.jsonl"
    source = {"Wice:0": ("secret passage", "secret claim")}
    stamp = {"model": "qwen3-4b", "prompt": SHA}
    jm.answer_all(jm.items([row]), {"Wice:0": row}, source, FakeSteps(), judge, stamp, out, 60)
    return out.read_text(encoding="utf-8")


def test_the_ledger_never_holds_dataset_text(tmp_path: Path) -> None:
    prompt = {"system": "s", "schema": {}, "max_tokens": 200}
    qwen = jm.qwen_judge(FakeSteps(), prompt, lambda _: '{"quote": "secret passage"}')
    mini = jm.minicheck_judge(FakeSteps(), lambda doc, claim: (0.75, "secret passage"))
    for name, judge in (("qwen", qwen), ("mini", mini)):
        text = run_one(tmp_path / name, judge)
        assert "secret" not in text
        assert jm.ledger([tmp_path / name / "ledger.jsonl"])[0]["broken"] is None


def test_a_dead_server_is_recorded_and_stops_the_job(tmp_path: Path) -> None:
    def gone(*_: Any) -> dict[str, Any]:
        raise jm.ServerGone("server gone")

    with pytest.raises(SystemExit, match="server stopped"):
        run_one(tmp_path, gone)
    assert jm.ledger([tmp_path / "ledger.jsonl"])[0]["broken"] == "server gone"


class Handler(BaseHTTPRequestHandler):
    seen: ClassVar[list[dict[str, Any]]] = []
    status = 200

    def do_POST(self) -> None:
        self.seen.append(json.loads(self.rfile.read(int(self.headers["content-length"]))))
        content = json.dumps({"choices": [{"message": {"content": "answer"}}]}).encode()
        self.send_response(self.status)
        self.send_header("content-length", str(len(content)))
        self.end_headers()
        self.wfile.write(content)

    def log_message(self, *_: Any) -> None:
        return


@pytest.fixture
def server() -> Iterator[str]:
    Handler.seen, Handler.status = [], 200
    held = HTTPServer(("127.0.0.1", 0), Handler)
    threading.Thread(target=held.serve_forever, daemon=True).start()
    yield f"http://127.0.0.1:{held.server_port}"
    held.shutdown()
    held.server_close()


def test_the_registered_settings_are_sent(server: str, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("http_proxy", "http://127.0.0.1:1")
    message = jm.body({"system": "s", "schema": {"type": "object"}, "max_tokens": 200}, "u")
    assert jm.send(server, message) == "answer"
    sent = Handler.seen[0]
    assert (sent["temperature"], sent["seed"], sent["max_tokens"]) == (0, 0, 200)
    assert sent["chat_template_kwargs"] == {"enable_thinking": False}
    assert sent["response_format"]["json_schema"]["schema"] == {"type": "object"}


def test_an_error_status_is_a_broken_call_and_a_closed_port_ends_the_job(server: str) -> None:
    Handler.status = 500
    with pytest.raises(jm.Broken, match="http 500"):
        jm.send(server, {})
    with pytest.raises(jm.ServerGone):
        jm.send("http://127.0.0.1:1", {})


def test_the_examples_are_made_up_single_sentences_with_both_classes() -> None:
    cases = json.loads((ROOT / "benchmarks/aggrefact/judge_examples.json").read_text(encoding="utf-8"))
    assert {c["expected"] for c in cases} == {"supported", "unsupported"}
    assert len({c["name"] for c in cases}) == len(cases)
