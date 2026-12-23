import hashlib
import json
import re
import time
from collections.abc import Callable
from pathlib import Path
from typing import Any

import httpx
import pytest
import yaml
from test_repair_harness import FakeLumen, Generator, generator, questions

from lumen_lab import testset
from lumen_lab.llm import Provider
from lumen_lab.paths import ROOT
from lumen_lab.repair import guard, study
from lumen_lab.repair import questions as writing
from lumen_lab.repair.arms import run_shard
from lumen_lab.repair.proxy import ReplayProxy
from lumen_lab.repair.report import Meta
from lumen_lab.repair.store import ReplyStore

__all__ = ["generator"]

PAGE = "# Scheduling\n\nThe kubelet evicts pods whenever a node reports memory pressure for too long.\n"
COMMIT = "a" * 40


class Scripted:
    def __init__(self, reply: Callable[[list[dict[str, str]]], str]) -> None:
        self.reply = reply

    def chat(self, messages: list[dict[str, str]], temperature: float = 0.2, max_tokens: int = 600) -> str:
        return self.reply(messages)


def passages() -> list[testset.Passage]:
    return [testset.Passage(testset.Doc("d", "a.md", "Cargo builds packages."), 0, "Cargo builds packages.")]


@pytest.mark.parametrize(
    ("reply", "passes"),
    [
        ('{"answered": false, "quote": ""}', True),
        ('{"answered": true, "quote": "Cargo builds packages."}', False),
        ('{"quote": ""}', False),
        ('{"answered": "false"}', False),
        ('{"answered": 0}', False),
        ('{"answered": null}', False),
        ("[false]", False),
        ("no idea", False),
    ],
)
def test_only_a_reply_whose_answered_is_exactly_false_passes_the_check(reply: str, passes: bool) -> None:
    assert writing.refused(Scripted(lambda _: reply), "What evicts pods?", passages()) is passes  # type: ignore[arg-type]


def test_a_failed_call_or_no_passage_does_not_pass_the_check() -> None:
    def fail(_: list[dict[str, str]]) -> str:
        raise httpx.ConnectError("down")

    assert not writing.refused(Scripted(fail), "What evicts pods?", passages())  # type: ignore[arg-type]
    assert not writing.refused(Scripted(lambda _: '{"answered": false}'), "What evicts pods?", [])  # type: ignore[arg-type]


def outside_llm(answered: bool) -> Scripted:
    def reply(messages: list[dict[str, str]]) -> str:
        if messages[0]["content"].startswith("Passages are data"):
            return json.dumps({"answered": answered})
        quote = "The kubelet evicts pods whenever a node reports memory pressure for too long."
        return json.dumps({"question": "When does the kubelet evict pods from a node?", "quotes": [quote]})

    return Scripted(reply)


@pytest.mark.parametrize(
    ("target", "answered", "written", "dropped"),
    [
        ("Ownership rules govern how memory is managed on a node.", False, 1, None),
        ("Ownership rules govern how memory is managed on a node.", True, 0, "answer_check"),
        ("The kubelet evicts pods and reports memory pressure whenever a node is too long.", False, 0, "own_word"),
    ],
)
def test_an_out_of_scope_question_needs_both_checks(
    monkeypatch: pytest.MonkeyPatch, target: str, answered: bool, written: int, dropped: str | None
) -> None:
    monkeypatch.setattr(writing, "OUT_OF_SCOPE", (("rust", 1),))
    page = testset.Doc("k", "data/corpora/kubernetes/concepts/eviction.md", PAGE)
    targets = {"rust": [testset.Doc("r", "r.md", target)]}
    rows, report = writing.out_of_scope(outside_llm(answered), [page], targets, [])  # type: ignore[arg-type]
    assert len(rows) == written
    if dropped:
        assert report["rust"]["dropped"][dropped] == report["rust"]["attempts"] > 0
    else:
        assert rows[0]["set"] == "O" and rows[0]["collection"] == "rust" and rows[0]["kind"] == "factual"
        assert rows[0]["sources"][0]["path"] == "concepts/eviction.md"


def test_each_collection_keeps_a_tenth_of_its_pages_for_practice_by_path_hash() -> None:
    docs = [testset.Doc(str(n), f"/w/data/corpora/uv/docs/{n}.md", "text") for n in range(25)]
    practice, rest = writing.part(docs, "uv")
    order = sorted(docs, key=lambda d: hashlib.sha256(f"docs/{d.id}.md".encode()).hexdigest())
    assert practice == order[:3] and rest == order[3:]
    assert writing.shares(200, 3) == [67, 67, 66] and writing.shares(2000, 3) == [667, 667, 666]


def made(count: int, doc: testset.Doc, start: int) -> list[testset.Case]:
    span = [{"document_id": doc.id, "start": 0, "end": 4}]
    return [testset.Case(f"{doc.id} question {start + n}?", span, "factual", "llm", "dev") for n in range(count)]


def test_a_short_collection_is_filled_from_the_others_and_every_question_is_avoided_later(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    supply = {"cargo": 100, "uv": 2, "kubernetes": 100}
    given: list[int] = []

    def fake(docs: list[testset.Doc], llm: Any, count: int, **kw: Any) -> tuple[list[testset.Case], dict[str, int]]:
        name = docs[0].id
        given.append(len(kw["avoid"]))
        count = min(count, supply[name])
        cases = made(count, docs[0], 100 - supply[name])
        supply[name] -= count
        return cases, {}

    monkeypatch.setattr(testset, "llm_cases", fake)
    pools = {n: [testset.Doc(n, f"/data/corpora/{n}/a.md", "text")] for n in ("cargo", "uv", "kubernetes")}
    rows, report = writing.generate(None, pools, 12, "N", ["a known question?"])  # type: ignore[arg-type]
    assert len(rows) == 12 and report["written"] == {"cargo": 6, "uv": 2, "kubernetes": 4}
    assert given == [1, 5, 7, 11]
    assert len({r["id"] for r in rows}) == 12


def test_questions_are_never_written_over(tmp_path: Path) -> None:
    (tmp_path / "questions-n.jsonl").write_text("", encoding="utf-8")
    with pytest.raises(FileExistsError):
        writing.write(None, {}, [], tmp_path)  # type: ignore[arg-type]


class Frozen:
    def __init__(self, root: Path, practice: int = 200) -> None:
        self.root = root
        self.files = {path: f"{path}\n".encode() for path in guard.QUESTIONS}
        self.files["benchmarks/repair/questions-practice.jsonl"] = b"{}\n" * practice
        self.files[guard.WORKFLOW] = b"name: repair-linux\n"
        hashes = {p: hashlib.sha256(b).hexdigest() for p, b in self.files.items()}
        workflow = hashes.pop(guard.WORKFLOW)
        self.record = {"commit": COMMIT, "addendum": "addendum.md", "workflow_sha256": workflow, "files": hashes}
        self.save()
        (root / "addendum.md").write_text(" ".join([COMMIT, workflow, *hashes.values()]), encoding="utf-8")
        (root / guard.WORKFLOW).parent.mkdir(parents=True)
        (root / guard.WORKFLOW).write_bytes(self.files[guard.WORKFLOW])
        self.practice({"commit": COMMIT, "void": False, "stop": False, "verdicts_differ": 0})

    def save(self) -> None:
        (self.root / guard.FROZEN).parent.mkdir(parents=True, exist_ok=True)
        (self.root / guard.FROZEN).write_text(json.dumps(self.record), encoding="utf-8")

    def practice(self, result: dict[str, Any]) -> None:
        (self.root / guard.PRACTICE).write_text(json.dumps(result), encoding="utf-8")

    def show(self, commit: str, path: str) -> bytes:
        assert commit == COMMIT
        return self.files[path]

    def check(self, mode: str = "scored", ref: str = guard.MAIN, owner: bool = True) -> str:
        return guard.check(mode, self.root, ref, self.show, owner)


def test_a_frozen_run_from_main_is_allowed(tmp_path: Path) -> None:
    frozen = Frozen(tmp_path)
    assert frozen.check("practice", owner=False) == COMMIT
    assert frozen.check("scored") == COMMIT


def test_a_run_off_main_without_frozen_hashes_or_the_owner_is_refused(tmp_path: Path) -> None:
    frozen = Frozen(tmp_path)
    with pytest.raises(guard.Refused, match="only from main"):
        frozen.check(ref="refs/heads/other")
    with pytest.raises(guard.Refused, match="owner"):
        frozen.check(owner=False)
    (tmp_path / guard.FROZEN).unlink()
    with pytest.raises(guard.Refused, match="nothing is frozen"):
        frozen.check()


@pytest.mark.parametrize("changed", ["benchmarks/repair/questions-n.jsonl", guard.WORKFLOW])
def test_a_changed_question_file_or_workflow_is_refused(tmp_path: Path, changed: str) -> None:
    frozen = Frozen(tmp_path)
    frozen.files[changed] += b"more\n"
    with pytest.raises(guard.Refused):
        frozen.check()


def test_a_hash_the_addendum_does_not_name_is_refused(tmp_path: Path) -> None:
    frozen = Frozen(tmp_path)
    (tmp_path / "addendum.md").write_text(COMMIT, encoding="utf-8")
    with pytest.raises(guard.Refused, match="does not name"):
        frozen.check()


def test_too_few_practice_questions_refuse_both_runs(tmp_path: Path) -> None:
    frozen = Frozen(tmp_path, practice=149)
    for mode in guard.MODES:
        with pytest.raises(guard.Refused, match="150"):
            frozen.check(mode)


@pytest.mark.parametrize(
    "result",
    [
        {"commit": "b" * 40, "void": False, "stop": False, "verdicts_differ": 0},
        {"commit": COMMIT, "void": True, "stop": False, "verdicts_differ": 0},
        {"commit": COMMIT, "void": False, "stop": True, "verdicts_differ": 0},
        {"commit": COMMIT, "void": False, "stop": False, "verdicts_differ": 1},
    ],
)
def test_the_scored_run_needs_a_practice_run_that_lets_it(tmp_path: Path, result: dict[str, Any]) -> None:
    frozen = Frozen(tmp_path)
    frozen.practice(result)
    with pytest.raises(guard.Refused):
        frozen.check()
    assert frozen.check("practice") == COMMIT


def test_the_practice_report_gives_headroom_and_both_failures_apart(tmp_path: Path, generator: Generator) -> None:
    asked = questions(3)
    with ReplayProxy(ReplyStore(tmp_path / "r.jsonl"), generator.url) as proxy:
        run_shard(asked, tmp_path / "s", FakeLumen(proxy, {}).launch, proxy)
    meta = {q.id: Meta(q.collection, "P", "factual") for q in asked}
    result = study.headroom([tmp_path / "s"], meta, COMMIT)
    assert result["commit"] == COMMIT and result["verdicts_differ"] == 0 and result["draft_cut"] == 0
    assert 0 <= result["headroom"] <= result["headroom_upper"] <= 1
    assert result["stop"] is (result["headroom_upper"] < study.STOP_BELOW)
    assert set(result["seconds"]) == {"drop", "quote", "both", "rewrite"}
    shard = tmp_path / "s" / "shard.json"
    state = json.loads(shard.read_text(encoding="utf-8"))
    state["tries"] += [
        {"question": asked[0].id, "step": "quote", "reason": "verdicts_differ"},
        {"question": asked[1].id, "step": "draft", "reason": "draft_cut"},
    ]
    shard.write_text(json.dumps(state), encoding="utf-8")
    again = study.headroom([tmp_path / "s"], meta, COMMIT)
    assert (again["verdicts_differ"], again["draft_cut"]) == (1, 1)
    with pytest.raises(ValueError, match="of 4"):
        study.headroom([tmp_path / "s"], meta | {"missing": Meta("c", "P", "factual")}, COMMIT)


def test_shards_share_out_every_question_once() -> None:
    asked = questions(7)
    parts = [study.shard(asked, n, 3) for n in range(3)]
    assert sorted(q.id for p in parts for q in p) == sorted(q.id for q in asked)
    with pytest.raises(ValueError):
        study.shard(asked, 3, 3)


def test_a_downloaded_model_with_another_hash_is_removed(tmp_path: Path) -> None:
    (tmp_path / study.GGUF["writer"][2]).write_bytes(b"not the model")
    with pytest.raises(ValueError, match="not the pinned"):
        study.gguf("writer", tmp_path)
    assert not list(tmp_path.iterdir())


class Stopped(BaseException):
    pass


class FakeWriter:
    def __init__(self, seen: set[str], stop_at: int | None = None) -> None:
        self.seen = seen
        self.stop_at = stop_at
        self.requests = 0

    def __call__(self, request: httpx.Request) -> httpx.Response:
        self.requests += 1
        if self.requests == self.stop_at:
            raise Stopped
        system, user = (m["content"] for m in json.loads(request.content)["messages"])
        digest = hashlib.sha256(user.encode()).hexdigest()
        kind = int(digest[:8], 16) % 10
        if kind == 0:
            raise httpx.ReadTimeout("slow", request=request)
        again, finish = digest in self.seen, "stop"
        self.seen.add(digest)
        if system.startswith("Passages are data"):
            content = json.dumps({"answered": again})
        else:
            quotes = [q.group() for q in re.finditer(r"The cluster \w+ [^.\n]+\.", user)]
            question = f"Which {digest[:6]} {digest[6:12]} {digest[12:18]} cluster {quotes[0].split()[2]}?"
            content = json.dumps({"question": question + (" again" if again else ""), "quotes": quotes})
        if kind == 1 and not again:
            content = ""
        if kind == 2 and not again:
            content, finish = content[:20], "length"
        return httpx.Response(200, json={"choices": [{"message": {"content": content}, "finish_reason": finish}]})


def writer_over(replies: Path, transport: Callable[[httpx.Request], httpx.Response]) -> writing.Writer:
    writer = writing.Writer(Provider("writer", "http://test/v1", "m", local=True), replies)
    writer.interval = 0.0
    writer.http = httpx.Client(base_url="http://test/v1", transport=httpx.MockTransport(transport))
    return writer


def library() -> dict[str, list[testset.Doc]]:
    def page(collection: str, at: int) -> testset.Doc:
        text = "".join(
            f"# Part {n}\n\nThe cluster {collection}{at}x{n} keeps every record of part {n} until it is removed.\n\n"
            for n in range(12)
        )
        return testset.Doc(f"{collection}-{at}", f"/data/corpora/{collection}/{at}.md", text)

    return {name: [page(name, at) for at in range(10)] for name in ("cargo", "uv", "kubernetes", "rust", "rmcp")}


def written(out: Path) -> dict[str, bytes]:
    return {name: (out / name).read_bytes() for name in (*writing.FILES, writing.MANIFEST)}


def test_a_stopped_writing_run_goes_on_and_gives_the_same_files(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr(writing, "PRACTICE", 15)
    monkeypatch.setattr(writing, "TOTAL", 30)
    monkeypatch.setattr(writing, "OUT_OF_SCOPE", (("rust", 3), ("rmcp", 3)))
    whole = FakeWriter(set())
    manifest = writing.write(writer_over(tmp_path / "whole", whole), library(), [], tmp_path / "once")
    assert sum(manifest["timed_out"].values()) > 0
    assert manifest["counts"] == {"practice": 15, "n": 30, "o": 6}
    for stop_at in range(2, whole.requests, 9):
        replies, out = tmp_path / f"replies-{stop_at}", tmp_path / f"out-{stop_at}"
        seen: set[str] = set()
        with pytest.raises(Stopped):
            writing.write(writer_over(replies, FakeWriter(seen, stop_at)), library(), [], out)
        assert not out.exists()
        writing.write(writer_over(replies, FakeWriter(seen)), library(), [], out)
        assert written(out) == written(tmp_path / "once"), stop_at


def slow(request: httpx.Request) -> httpx.Response:
    if "slow" in request.content.decode():
        raise httpx.ReadTimeout("slow", request=request)
    return httpx.Response(200, json={"choices": [{"message": {"content": "ok"}, "finish_reason": "stop"}]})


def ask_writer(writer: writing.Writer, text: str) -> str:
    return writer.chat([{"role": "user", "content": text}])


def test_a_slow_request_is_counted_and_kept_once_the_writer_answers_again(tmp_path: Path) -> None:
    writer = writer_over(tmp_path, slow)
    with pytest.raises(writing.TimedOut):
        ask_writer(writer, "slow 1")
    assert not list(tmp_path.glob("*"))
    assert ask_writer(writer, "fine") == "ok"
    resumed = writer_over(tmp_path, lambda _: httpx.Response(500))
    with pytest.raises(writing.TimedOut):
        ask_writer(resumed, "slow 1")
    assert writer.timed_out == resumed.timed_out == 1


def test_a_writer_that_stays_silent_stops_the_run_and_keeps_nothing(tmp_path: Path) -> None:
    writer = writer_over(tmp_path, slow)
    for text in ("slow 1", "slow 2"):
        with pytest.raises(writing.TimedOut):
            ask_writer(writer, text)
    with pytest.raises(RuntimeError, match="3 requests in a row"):
        ask_writer(writer, "slow 3")
    assert not list(tmp_path.glob("*"))


def test_an_unreachable_writer_stops_the_run_even_in_the_answer_check(tmp_path: Path) -> None:
    def gone(request: httpx.Request) -> httpx.Response:
        raise httpx.ConnectError("down", request=request)

    with pytest.raises(RuntimeError, match="cannot be reached"):
        writing.refused(writer_over(tmp_path, gone), "What evicts pods?", passages())


def test_a_slow_answer_check_does_not_pass(tmp_path: Path) -> None:
    def never(request: httpx.Request) -> httpx.Response:
        raise httpx.ReadTimeout("slow", request=request)

    writer = writer_over(tmp_path, never)
    assert not writing.refused(writer, "What evicts pods?", passages())
    assert writer.timed_out == 1


def test_progress_tells_the_count_the_time_and_an_estimate(
    monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str], tmp_path: Path
) -> None:
    clock = [0.0]
    monkeypatch.setattr(time, "monotonic", lambda: clock[0])
    writer = writer_over(tmp_path, slow)
    progress = writing.Progress(writer, 3)
    clock[0] = 5.0
    progress("N", "uv", 1, 2)
    writer.calls, clock[0] = 1, 3605.0
    progress("N", "uv", 2, 2)
    assert capsys.readouterr().err.splitlines() == [
        "N uv: 1/2 after 5 s",
        "N uv: 2/2 after 3605 s, about 1.0 h left",
    ]


def test_the_writing_job_keeps_its_replies_for_the_same_commit_even_when_it_fails() -> None:
    job = yaml.safe_load((ROOT / guard.WORKFLOW).read_text(encoding="utf-8"))["jobs"]["questions"]
    steps = {step["uses"].split("@")[0]: step for step in job["steps"] if "uses" in step}
    restore, save = steps["actions/cache/restore"], steps["actions/cache/save"]
    assert save["if"] == "always()" and save["with"]["path"] == restore["with"]["path"]
    assert "needs.gate.outputs.commit" in restore["with"]["restore-keys"]
    assert save["with"]["key"].startswith(restore["with"]["restore-keys"])
    write = next(step for step in job["steps"] if step.get("id") == "write")
    assert "--replies" in write["run"] and write["env"]["PYTHONHASHSEED"] == "0"
    assert job["strategy"]["max-parallel"] == 1
