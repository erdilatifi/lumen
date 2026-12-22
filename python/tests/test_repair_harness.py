import json
import sys
import threading
import traceback
from collections.abc import Iterator, Sequence
from contextlib import contextmanager
from dataclasses import replace
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path
from typing import Any

import httpx
import pytest
import yaml

from lumen_lab.paths import ROOT
from lumen_lab.repair import arms, records
from lumen_lab.repair.arms import (
    ARMS,
    DRAFT,
    Failure,
    Question,
    ServerUnusable,
    Setup,
    confirm_checker,
    launcher,
    run_shard,
    settle,
    sweep,
    void,
)
from lumen_lab.repair.proxy import Call, ReplayProxy
from lumen_lab.repair.records import StepFailed, split
from lumen_lab.repair.store import FIXED_CODE, REWRITE_PREFIX, ReplyStore, read_request

CODES = ("0" * 31 + "a", "0" * 31 + "b")
SECRET = "The cache holds 512 entries"
HTTP = httpx.Client(timeout=20)


def draft_body(question: str = "How many entries?") -> dict[str, Any]:
    return {
        "model": "m",
        "messages": [{"role": "system", "content": "Answer."}, {"role": "user", "content": question}],
        "max_tokens": 512,
        "temperature": 0.1,
        "stream": True,
    }


def rewrite_body(code: str, sentence: str = "It holds 9.") -> dict[str, Any]:
    user = f"Sentence that failed the check: {sentence}\n<<evidence {code} [S1]>>\n{SECRET}\n<<end {code}>>\n"
    return {
        "model": "m",
        "messages": [{"role": "system", "content": f"{REWRITE_PREFIX}{code}. Go."}, {"role": "user", "content": user}],
        "max_tokens": 160,
        "temperature": 0.0,
        "stream": True,
    }


class Generator:
    def __init__(self) -> None:
        self.seen: list[dict[str, Any]] = []
        self.text: str | None = "It holds 512 entries [S1]."
        self.finish = "stop"
        self.failing = 0
        outer = self

        class Handler(BaseHTTPRequestHandler):
            def log_message(self, format: str, *args: Any) -> None:
                return

            def do_POST(self) -> None:
                body = json.loads(self.rfile.read(int(self.headers["content-length"])))
                outer.seen.append(body)
                failed = outer.failing > 0
                outer.failing -= failed
                value = {
                    "choices": [{"message": {"content": outer.text}, "finish_reason": outer.finish}],
                    "usage": {"prompt_tokens": 7, "completion_tokens": 3},
                }
                payload = json.dumps(value).encode()
                self.send_response(500 if failed else 200)
                self.send_header("content-length", str(len(payload)))
                self.end_headers()
                self.wfile.write(payload)

        self.server = HTTPServer(("127.0.0.1", 0), Handler)
        self.url = f"http://127.0.0.1:{self.server.server_address[1]}/v1"
        threading.Thread(target=self.server.serve_forever, daemon=True).start()


@pytest.fixture
def generator() -> Iterator[Generator]:
    running = Generator()
    yield running
    running.server.shutdown()
    running.server.server_close()


def said(response: httpx.Response) -> str:
    assert response.status_code == 200, response.text
    lines = [line.removeprefix("data: ") for line in response.text.split("\n") if line.startswith("data: {")]
    return "".join(json.loads(line)["choices"][0]["delta"].get("content", "") for line in lines)


def call(proxy: ReplayProxy, body: dict[str, Any]) -> httpx.Response:
    return HTTP.post(f"{proxy.url}/chat/completions", json=body)


def test_a_rewrite_is_replayed_after_its_recorded_time_whatever_its_code(tmp_path: Path, generator: Generator) -> None:
    slept: list[float] = []
    generator.text = f"It holds 512 entries [S1]. {CODES[0]}"
    with ReplayProxy(ReplyStore(tmp_path / "r.jsonl"), generator.url, slept.append) as proxy:
        assert said(call(proxy, rewrite_body(CODES[0]))) == f"It holds 512 entries [S1]. {CODES[0]}"
        assert slept == []
        assert said(call(proxy, rewrite_body(CODES[1]))) == f"It holds 512 entries [S1]. {CODES[1]}"
        calls, failures = proxy.take()
        stored = next(iter(proxy.store.replies.values()))
    assert slept == [stored.ms / 1000] and stored.ms > 0
    assert FIXED_CODE in stored.text and CODES[0] not in stored.text
    assert [c.replayed for c in calls] == [False, True] and failures == []
    assert calls[0].completion_tokens == 3
    assert len(generator.seen) == 1 and generator.seen[0]["stream"] is False
    assert CODES[0] in generator.seen[0]["messages"][0]["content"]


def test_requests_that_differ_in_anything_but_the_code_are_kept_apart() -> None:
    same = {read_request(rewrite_body(code)).key for code in CODES}
    assert len(same) == 1
    assert read_request(rewrite_body(CODES[0], "It holds 8.")).key not in same
    warmer = rewrite_body(CODES[0]) | {"temperature": 0.5}
    assert read_request(warmer).key not in same
    assert read_request(draft_body()).kind == "draft"
    with pytest.raises(ValueError, match="no readable code"):
        read_request(rewrite_body("short"))


def test_an_arm_never_generates_a_draft(tmp_path: Path, generator: Generator) -> None:
    with ReplayProxy(ReplyStore(tmp_path / "r.jsonl"), generator.url) as proxy:
        assert call(proxy, draft_body()).status_code == 424
        assert proxy.take()[1] == ["draft_not_stored"] and generator.seen == []
        proxy.record_drafts = True
        first = said(call(proxy, draft_body()))
    with ReplayProxy(ReplyStore(tmp_path / "r.jsonl"), generator.url) as proxy:
        generator.text = "Something else."
        assert said(call(proxy, draft_body())) == first
        assert len(generator.seen) == 1


def test_a_failed_or_cut_reply_is_not_stored(tmp_path: Path, generator: Generator) -> None:
    with ReplayProxy(ReplyStore(tmp_path / "r.jsonl"), generator.url) as proxy:
        proxy.record_drafts = True
        generator.failing = 1
        assert call(proxy, draft_body()).status_code == 424
        generator.finish = "length"
        assert call(proxy, draft_body()).status_code == 424
        assert proxy.take()[1] == ["generator_failed", "draft_cut"] and proxy.store.replies == {}
        assert '"finish_reason": "length"' in call(proxy, rewrite_body(CODES[0])).text
        calls, failures = proxy.take()
    assert calls[0].cut and failures == []


def test_a_reply_without_text_is_a_failure_and_is_not_stored(tmp_path: Path, generator: Generator) -> None:
    generator.text = None
    with ReplayProxy(ReplyStore(tmp_path / "r.jsonl"), generator.url) as proxy:
        proxy.record_drafts = True
        for body in (draft_body(), rewrite_body(CODES[0])):
            assert call(proxy, body).status_code == 424
        assert proxy.take() == ([], ["generator_failed"] * 2) and proxy.store.replies == {}


@pytest.mark.parametrize("ms", [None, "12", True, -1, float("nan")])
def test_a_stored_reply_without_its_time_is_refused(tmp_path: Path, ms: Any) -> None:
    row = {"key": "k", "kind": "rewrite", "text": "t", "finish": "stop", "prompt_tokens": 1, "completion_tokens": 1}
    path = tmp_path / "r.jsonl"
    path.write_text(json.dumps(row | {"ms": ms}) + "\n", encoding="utf-8")
    with pytest.raises(ValueError, match="no recorded time"):
        ReplyStore(path)
    path.write_text(json.dumps(row) + "\n", encoding="utf-8")
    with pytest.raises(ValueError, match="no recorded time"):
        ReplyStore(path)


def test_a_line_cut_by_a_stopped_run_is_dropped_and_a_repeated_key_refused(tmp_path: Path) -> None:
    row = {"key": "k", "kind": "draft", "text": "t\u2028u", "finish": "stop", "ms": 1.0}
    line = json.dumps(row | {"prompt_tokens": 1, "completion_tokens": 1}, ensure_ascii=False) + "\n"
    path = tmp_path / "r.jsonl"
    path.write_bytes((line + '{"key": "half').encode())
    assert list(ReplyStore(path).replies) == ["k"] and path.read_bytes() == line.encode()
    path.write_bytes((line + line).encode())
    with pytest.raises(ValueError, match="twice"):
        ReplyStore(path)


def test_replies_and_shards_are_refused_inside_the_repository(tmp_path: Path, generator: Generator) -> None:
    with pytest.raises(ValueError, match="outside git"):
        ReplyStore(ROOT / "python" / "runs" / "r.jsonl")
    with (
        ReplayProxy(ReplyStore(tmp_path / "r.jsonl"), generator.url) as proxy,
        pytest.raises(ValueError, match="outside git"),
    ):
        run_shard([], ROOT / "python" / "runs" / "shard", lambda arm: pytest.fail(arm), proxy)


def claim(index: int, sentence: str, verdict: str) -> dict[str, Any]:
    return {
        "type": "claim_check",
        "sentence_index": index,
        "sentence": sentence,
        "cited": ["S1"],
        "verdict": verdict,
        "score": 0.5,
        "evidence": [{"text": SECRET}],
    }


def repair(index: int, text: str | None, ms: float, strategy: str = "quote") -> dict[str, Any]:
    rejected = None if text else "not_supported"
    return {
        "sentence_index": index,
        "original": "It holds 9.",
        "outcome": "repaired" if text else "discarded",
        "attempts": [{"strategy": strategy, "text": text or "", "rejected": rejected, "ms": ms}],
        "text": text,
        "generator_calls": int(strategy == "rewrite"),
        "ms": ms,
    }


def answered(verdicts: Sequence[str], repairs: Sequence[dict[str, Any]] = (), **done: Any) -> list[dict[str, Any]]:
    fixed = {r["sentence_index"] for r in repairs if r["text"]}
    dropped = [i for i, v in enumerate(verdicts) if v != "supported" and i not in fixed]
    source = {"tag": "S1", "document_id": "d1", "start": 0, "end": 27, "text": SECRET, "tokens": 6}
    return [
        {"type": "retrieval", "query": "How many entries?", "sources": [source]},
        *({"type": "citation", "sentence_index": i, "source_tags": ["S1"]} for i in range(len(verdicts))),
        *(claim(i, f"{SECRET} {i} [S1].", v) for i, v in enumerate(verdicts)),
        {
            "type": "done",
            "answer": " ".join(f"{SECRET} {i} [S1]." for i in range(len(verdicts))),
            "verified_answer": "shown",
            "generator": "replay/m",
            "status": "verified",
            "dropped": dropped,
            "repairs": list(repairs),
            "coverage": 0.5,
            "timings": {"total_ms": 9.0},
        }
        | done,
    ]


def test_a_record_keeps_counts_and_times_but_no_document_text() -> None:
    fixes = [repair(1, f"{SECRET} [S2].", 700.0), repair(2, None, 300.0, "rewrite"), repair(3, "Yes [S1].", 50.0)]
    record, texts = split("q1", "both", answered(["supported", *["unsupported"] * 3], fixes), [], [])
    assert record["draft_sentences"] == 4
    assert [s["released"] for s in record["sentences"]] == [True, False, False, False]
    assert [r["finished_ms"] for r in record["repairs"]] == [700.0, 1000.0, 1050.0]
    assert [r["strategy"] for r in record["repairs"]] == ["quote", None, "quote"]
    assert (
        record["repairs"][0]["cited"] == ["S2"] and record["repairs"][1]["attempts"][0]["rejected"] == "not_supported"
    )
    assert record["repair_ms"] == 0.0
    assert "cache" not in json.dumps(record) and "entries" not in json.dumps(record)
    assert texts["sources"] == {"S1": SECRET} and texts["repairs"] == {"1": f"{SECRET} [S2].", "3": "Yes [S1]."}


def test_abstentions_and_refusals_are_results_with_their_own_sentence_counts() -> None:
    said_no = {"type": "abstain", "reason": "unsupported_answer"}
    checked = [*answered(["unsupported"] * 2, status="abstained", dropped=[]), said_no]
    record, _ = split("q", "drop", checked, [], [])
    assert record["draft_sentences"] == 2 and record["abstained"]["stage"] == "check"
    refusal = [*answered(["unsupported"], status="abstained", answer=records.REFUSAL, dropped=[]), said_no]
    record, _ = split("q", "drop", refusal, [], [])
    assert record["draft_sentences"] == 0 and record["abstained"]["stage"] == "refusal"
    nothing = [*answered([], status="abstained", answer="", generator="none"), said_no]
    record, _ = split("q", "drop", nothing, [], [])
    assert record["draft_sentences"] == 0 and record["abstained"]["stage"] == "retrieval"


@pytest.mark.parametrize(
    ("events", "failures", "reason"),
    [
        (answered(["supported"], generator="extractive (provider unavailable)"), [], "generator_failed"),
        (answered(["supported"], error="gone"), [], "server_failed"),
        (answered(["supported"])[:-1], [], "server_failed"),
        (answered(["supported"], status="provisional"), [], "server_failed"),
        ([e for e in answered(["supported"]) if e["type"] != "claim_check"], [], "unchecked_sentence"),
        (answered(["unsupported"], dropped=[]), [], "inconsistent"),
        (answered(["supported"]), ["generator_failed"], "generator_failed"),
    ],
)
def test_a_broken_step_is_a_failure_and_not_a_result(
    events: list[dict[str, Any]], failures: list[str], reason: str
) -> None:
    with pytest.raises(StepFailed, match=reason):
        split("q", "quote", events, [], failures)


def test_a_rewrite_that_failed_unseen_is_a_failure_and_a_cut_one_is_a_result() -> None:
    lost = repair(0, None, 5.0, "rewrite")
    lost["attempts"][0]["rejected"] = "generator_failed"
    events = answered(["unsupported", "supported"], [lost])
    whole = Call("rewrite", "k", 5.0, 1, 1, False, False)
    with pytest.raises(StepFailed, match="generator_failed"):
        split("q", "rewrite", events, [whole], [])
    record, _ = split("q", "rewrite", events, [replace(whole, cut=True)], [])
    assert record["calls"][0]["cut"] and record["repairs"][0]["outcome"] == "discarded"


def attempt(index: int, reason: str, calls: int = 1) -> dict[str, Any]:
    made = repair(index, None, 5.0, "rewrite") | {"generator_calls": calls}
    made["attempts"][0]["rejected"] = reason
    return made


def test_a_cut_reply_explains_only_its_own_attempt() -> None:
    whole = Call("rewrite", "k", 5.0, 1, 1, False, False)
    cut = replace(whole, cut=True)
    events = answered(["unsupported"] * 2 + ["supported"], [attempt(0, "generator_failed"), attempt(1, "timeout")])
    for calls in ([whole, cut], [cut], []):
        with pytest.raises(StepFailed, match="generator_failed"):
            split("q", "rewrite", events, calls, [])
    assert split("q", "rewrite", events, [cut, whole], [])[0]["repairs"][1]["attempts"][0]["rejected"] == "timeout"


def test_a_spent_budget_is_a_result_unless_its_request_failed() -> None:
    events = answered(["unsupported", "supported"], [attempt(0, "timeout")])
    cut = Call("rewrite", "k", 5.0, 1, 1, False, True)
    for calls in ([], [cut], [replace(cut, cut=False)]):
        assert split("q", "both", events, calls, [])[0]["repairs"][0]["outcome"] == "discarded"
    with pytest.raises(StepFailed, match="generator_failed"):
        split("q", "both", events, [], ["generator_failed"])


class Checker:
    def __init__(self, report: Any) -> None:
        self.report = report

    def post(self, path: str, body: Any) -> Any:
        assert path == "/v1/verify" and body["answer"] not in body["passages"][0]
        if isinstance(self.report, Exception):
            raise self.report
        return self.report


def checked_by(backend: str, *scores: float) -> dict[str, Any]:
    return {"verifier": {"backend": backend}, "sentences": [{"score": s} for s in scores]}


def test_a_server_is_used_only_with_its_configured_checker_working() -> None:
    configs = ROOT / "configs"
    model = yaml.safe_load((configs / "pipelines" / "default.yaml").read_text(encoding="utf-8"))["verify"]["model"]
    confirm_checker(Checker(checked_by(model, 0.02)), configs)
    for report, reason in (
        (RuntimeError(f"POST /v1/verify -> 503: {SECRET}"), "did not load"),
        (httpx.ReadTimeout(SECRET), "did not load"),
        ({"detail": SECRET}, "did not load"),
        (checked_by("lexical", 0.9), "does not use"),
        (checked_by(model, 0.0), "no score"),
        (checked_by(model), "no score"),
    ):
        with pytest.raises(ServerUnusable, match=reason) as raised:
            confirm_checker(Checker(report), configs)
        assert SECRET not in "".join(traceback.format_exception(raised.value))


def test_a_server_that_does_not_start_stops_the_shard_without_showing_its_log(
    tmp_path: Path, generator: Generator
) -> None:
    (tmp_path / "data").mkdir()
    setup = Setup(Path(sys.executable), tmp_path / "data", tmp_path, "m")
    with (
        ReplayProxy(ReplyStore(tmp_path / "r.jsonl"), generator.url) as proxy,
        pytest.raises(ServerUnusable) as raised,
    ):
        run_shard(questions(2), tmp_path / "s", launcher(setup, proxy.url), proxy)
    assert str(raised.value) == "the server did not start, exit code 2"
    assert "option" not in "".join(traceback.format_exception(raised.value))
    with pytest.raises(FileNotFoundError):
        settle([tmp_path / "s"])


class FakeLumen:
    def __init__(self, proxy: ReplayProxy, broken: dict[tuple[str, str], int]) -> None:
        self.proxy = proxy
        self.broken = broken
        self.unchecked: dict[tuple[str, str], int] = {}
        self.launched: list[str] = []
        self.asked: list[tuple[str, str]] = []

    @contextmanager
    def launch(self, arm: str) -> Iterator["FakeLumen"]:
        self.launched.append(arm)
        self.arm = arm
        yield self

    def post(self, path: str, body: Any) -> Any:
        assert path == "/v1/query" and (body.get("verify") is False) == (self.arm == DRAFT)
        self.asked.append((self.arm, body["query"]))
        left = self.broken.get((self.arm, body["query"]), 0)
        if left:
            self.broken[(self.arm, body["query"])] = left - 1
            raise RuntimeError("POST /v1/query -> 500")
        if call(self.proxy, draft_body(body["query"])).status_code != 200:
            return answered(["supported"], generator="extractive (provider unavailable)")
        repaired = []
        if self.arm in ("both", "rewrite"):
            code = CODES[self.arm == "both"]
            repaired = [repair(1, said(call(self.proxy, rewrite_body(code, body["query"]))), 5.0, "rewrite")]
        silent = self.unchecked.get((self.arm, body["query"]), 0)
        self.unchecked[(self.arm, body["query"])] = max(0, silent - 1)
        return answered(["unsupported" if silent else "supported", "unsupported"], repaired)


def questions(count: int) -> list[Question]:
    return [Question(f"q{i}", "docs", f"Question {i}?") for i in range(count)]


def test_every_arm_gets_the_same_draft_and_the_same_rewrite(tmp_path: Path, generator: Generator) -> None:
    with ReplayProxy(ReplyStore(tmp_path / "r.jsonl"), generator.url) as proxy:
        lumen = FakeLumen(proxy, {})
        run_shard(questions(3), tmp_path / "s", lumen.launch, proxy)
        assert len(generator.seen) == 6
        run_shard(questions(3), tmp_path / "s", lumen.launch, proxy)
        assert len(generator.seen) == 6
    assert lumen.launched == [DRAFT, *ARMS] * 2
    summary, rows = settle([tmp_path / "s"])
    assert summary == {"questions": 3, "removed": 0, "void": False, "failures": {}, "failed_tries": {}}
    assert {arm: len(r) for arm, r in rows.items()} == dict.fromkeys(ARMS, 3)
    assert rows["both"][0]["repairs"][0]["text_sha256"] == rows["rewrite"][0]["repairs"][0]["text_sha256"]


def test_a_failing_question_is_tried_three_times_on_fresh_servers(tmp_path: Path, generator: Generator) -> None:
    with ReplayProxy(ReplyStore(tmp_path / "r.jsonl"), generator.url) as proxy:
        lumen = FakeLumen(proxy, {("drop", "Question 1?"): 2, ("drop", "Question 2?"): 3})
        noted: list[Failure] = []
        sweep(DRAFT, questions(4), lumen.launch, proxy, noted.append)
        lumen.launched.clear()
        rows, failures = sweep("drop", questions(4), lumen.launch, proxy, noted.append)
    assert [r["question"] for r, _ in rows] == ["q0", "q1", "q3"]
    assert failures == [Failure("q2", "drop", "server_failed")]
    assert noted == [Failure(q, "drop", "server_failed") for q in ("q1", "q1", "q2", "q2", "q2")]
    assert lumen.launched == ["drop"] * 6


def test_a_question_that_fails_in_one_arm_leaves_every_arm(tmp_path: Path, generator: Generator) -> None:
    with ReplayProxy(ReplyStore(tmp_path / "r.jsonl"), generator.url) as proxy:
        lumen = FakeLumen(proxy, {("quote", "Question 7?"): 3})
        run_shard(questions(50), tmp_path / "s", lumen.launch, proxy)
    assert ("both", "Question 7?") not in lumen.asked
    summary, rows = settle([tmp_path / "s"])
    assert summary["removed"] == 1 and not summary["void"] and summary["failures"] == {"quote:server_failed": 1}
    assert all("q7" not in {r["question"] for r in kept} and len(kept) == 49 for kept in rows.values())
    summary, rows = settle([tmp_path / "s"], [Failure("q7", "judge", "failed"), Failure("q8", "judge", "failed")])
    assert summary["removed"] == 2 and summary["void"] and rows == {}


def test_first_verdicts_that_differ_between_arms_are_tried_again_and_then_removed(
    tmp_path: Path, generator: Generator
) -> None:
    with ReplayProxy(ReplyStore(tmp_path / "r.jsonl"), generator.url) as proxy:
        lumen = FakeLumen(proxy, {})
        lumen.unchecked = {("quote", "Question 3?"): 2, ("both", "Question 7?"): 3}
        run_shard(questions(50), tmp_path / "s", lumen.launch, proxy)
    assert lumen.launched == [DRAFT, "drop", *["quote"] * 3, *["both"] * 4, "rewrite"]
    summary, rows = settle([tmp_path / "s"])
    assert summary["failures"] == {"both:verdicts_differ": 1} and not summary["void"]
    assert summary["failed_tries"] == {"both:verdicts_differ": 3, "quote:verdicts_differ": 2}
    stored = json.loads((tmp_path / "s" / "shard.json").read_text(encoding="utf-8"))
    differ = [Failure("q3", "quote", "verdicts_differ")] * 2 + [Failure("q7", "both", "verdicts_differ")] * 3
    assert stored["tries"] == [vars(f) for f in differ]
    assert {len(kept) for kept in rows.values()} == {49}
    path = tmp_path / "s" / "records-quote.jsonl"
    first, *rest = path.read_text(encoding="utf-8").splitlines()
    changed = json.loads(first)
    changed["sentences"][0]["verdict"] = "unsupported"
    path.write_text("\n".join([json.dumps(changed), *rest]) + "\n", encoding="utf-8")
    with pytest.raises(ValueError, match="same first verdicts"):
        settle([tmp_path / "s"])


def test_a_failed_try_is_still_counted_after_a_crash_and_restart(tmp_path: Path, generator: Generator) -> None:
    with ReplayProxy(ReplyStore(tmp_path / "r.jsonl"), generator.url) as proxy:
        lumen = FakeLumen(proxy, {})
        lumen.unchecked = {("quote", "Question 1?"): 1}

        @contextmanager
        def crashing(arm: str) -> Iterator[Any]:
            if arm == "both":
                raise ServerUnusable("the server did not start")
            with lumen.launch(arm) as client:
                yield client

        with pytest.raises(ServerUnusable):
            run_shard(questions(2), tmp_path / "s", crashing, proxy)
        run_shard(questions(2), tmp_path / "s", lumen.launch, proxy)
    summary, _ = settle([tmp_path / "s"])
    assert summary["failures"] == {} and summary["failed_tries"] == {"quote:verdicts_differ": 1}


def test_the_limit_is_more_than_two_percent() -> None:
    assert not void(2, 100) and void(3, 100) and not void(46, 2340) and void(47, 2340) and void(0, 0)


def test_settle_refuses_missing_repeated_and_unequal_records(tmp_path: Path, generator: Generator) -> None:
    with ReplayProxy(ReplyStore(tmp_path / "r.jsonl"), generator.url) as proxy:
        run_shard(questions(2), tmp_path / "s", FakeLumen(proxy, {}).launch, proxy)
    with pytest.raises(ValueError, match="two shards"):
        settle([tmp_path / "s", tmp_path / "s"])
    with pytest.raises(ValueError, match="not asked"):
        settle([tmp_path / "s"], [Failure("other", "judge", "failed")])
    path = tmp_path / "s" / "records-quote.jsonl"
    first, second = path.read_text(encoding="utf-8").splitlines()
    path.write_text(first + "\n", encoding="utf-8")
    with pytest.raises(ValueError, match="neither a record nor a failure"):
        settle([tmp_path / "s"])
    path.write_text(first + "\n" + json.dumps(json.loads(second) | {"draft_sha256": "x"}) + "\n", encoding="utf-8")
    with pytest.raises(ValueError, match="same draft"):
        settle([tmp_path / "s"])


def test_an_arm_changes_only_the_repair_setting_of_the_default_pipeline(tmp_path: Path) -> None:
    source = ROOT / "configs"
    shipped = yaml.safe_load((source / "pipelines" / "default.yaml").read_text(encoding="utf-8"))
    for arm, setting in ARMS.items():
        arms.write_configs(source, tmp_path / arm, setting, "http://127.0.0.1:1/v1", "m")
        written = yaml.safe_load((tmp_path / arm / "pipelines" / "default.yaml").read_text(encoding="utf-8"))
        assert written["verify"].pop("repair", None) == setting
        assert written == shipped
        providers = yaml.safe_load((tmp_path / arm / "providers.yaml").read_text(encoding="utf-8"))["providers"]
        assert [p["name"] for p in providers] == ["replay"] and providers[0]["timeout_secs"] > 60
    assert {(s["quote"], s["rewrite"]) for s in ARMS.values() if s} == {(True, False), (True, True), (False, True)}
    assert all((s["max_sentences"], s["budget_ms"], s["max_rewrites"]) == (8, 60_000, 1) for s in ARMS.values() if s)


def test_settings_of_the_calling_shell_do_not_reach_an_arm(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    monkeypatch.setenv("LUMEN_PIPELINE", "tuned")
    monkeypatch.setenv("LUMEN_LEARNING_EXPLORE", "1")
    env = arms.environment(tmp_path / "configs", tmp_path)
    assert "LUMEN_PIPELINE" not in env and "LUMEN_LEARNING_EXPLORE" not in env
    assert env["LUMEN_LEARNING_MEMORY"] == "0"


def test_the_markers_match_the_product() -> None:
    repair_rs = (ROOT / "crates" / "lumen-verify" / "src" / "repair.rs").read_text(encoding="utf-8")
    joined = "".join(line.strip().removesuffix("\\") for line in repair_rs.splitlines())
    assert REWRITE_PREFIX + "{nonce}. " in joined
    claims_rs = (ROOT / "crates" / "lumen-verify" / "src" / "claims.rs").read_text(encoding="utf-8")
    assert f'pub const REFUSAL: &str = "{records.REFUSAL}";' in claims_rs
