import re
from collections.abc import Iterator
from contextlib import contextmanager
from pathlib import Path
from typing import Any

import pytest

from lumen_lab.paths import ROOT
from lumen_lab.repair import pb13, ragtruth

SOURCE = "The server listens on port 7700 and accepts at most 64 connections."


class Proxy:
    def __init__(self) -> None:
        self.script: dict[str, str] = {}

    def take(self) -> tuple[list[Any], list[str]]:
        return [], []


class Server:
    def __init__(self, proxy: Proxy) -> None:
        self.proxy = proxy
        self.queries: list[dict[str, Any]] = []
        self.checked: list[str] = []

    def post(self, path: str, body: Any) -> Any:
        if path == "/v1/verify":
            self.checked.append(body["answer"])
            sentences = [s for s in re.split(r"(?<=\.) ", body["answer"]) if s]
            return {
                "sentences": [
                    {"index": i, "text": s, "verdict": "unsupported" if "Wrong" in s else "supported"}
                    for i, s in enumerate(sentences)
                ]
            }
        self.queries.append(body)
        draft = self.proxy.script["draft"]
        found = [s for s in re.split(r"(?<=\.) ", draft) if s]
        claims = [
            {
                "type": "claim_check",
                "sentence_index": i,
                "sentence": re.sub(r" \[S\d+\]", "", s),
                "verdict": "unsupported" if "Wrong" in s or s == "x." else "supported",
                "cited": ["S1"],
            }
            for i, s in enumerate(found)
        ]
        bad = [c["sentence_index"] for c in claims if c["verdict"] != "supported"]
        released = len(bad) < len(claims)
        repairs = [
            {
                "sentence_index": i,
                "outcome": "repaired",
                "text": "The server listens on port 7700, and it accepts at most 64 connections [S1].",
                "attempts": [{"strategy": "rewrite", "rejected": None, "ms": 1.0}],
                "generator_calls": 1,
                "ms": 1.0,
            }
            for i in bad
            if released
        ]
        done = {
            "type": "done",
            "answer": draft,
            "generator": "replay",
            "status": "verified" if released else "abstained",
            "dropped": [i for i in bad if not repairs],
            "repairs": repairs,
            "timings": {"total_ms": 1.0},
        }
        events = [{"type": "retrieval", "query": body["query"], "sources": [_source()]}, done]
        events += claims + [{"type": "citation", "sentence_index": c["sentence_index"]} for c in claims]
        return events if released else [*events, {"type": "abstain", "reason": "unsupported_answer"}]


def _source() -> dict[str, Any]:
    return {"tag": "S1", "text": SOURCE, "document_id": "d", "start": 0, "end": len(SOURCE)}


def responses(task: str) -> dict[str, dict[str, str]]:
    text = "It listens on port 7700. Wrong, it takes 900 connections."
    return {
        str(n): {"id": str(n), "source_id": f"s{n}", "task": task, "question": "Q?", "source": SOURCE, "response": text}
        for n in range(4)
    }


def run(work: Path, server: Server, task: str, target: int) -> tuple[list[dict[str, Any]], dict[str, Any]]:
    rows = responses(task)
    allowed = ragtruth.Allowed({r: v["source_id"] for r, v in rows.items()}, {}, {})

    @contextmanager
    def launch(arm: str) -> Iterator[Server]:
        yield server

    return pb13.sample(rows, allowed, work, lambda data: launch, lambda s, d: None, server.proxy, target, batch=2)


def test_the_sample_stops_at_the_target_and_a_rerun_repeats_nothing(tmp_path: Path) -> None:
    server = Server(Proxy())
    rewrites, summary = run(tmp_path, server, "Summary", 3)
    assert summary["accepted"] == 3
    assert len({r["id"] for r in rewrites}) == 3
    assert rewrites[0]["passages"] == [["S1", SOURCE]]
    assert all(q["relevance"] is False for q in server.queries)
    again = Server(Proxy())
    assert run(tmp_path, again, "Summary", 3) == (rewrites, summary)
    assert again.queries == [] and again.checked == []


def test_the_list_ending_early_is_reported_and_qa_keeps_the_off_topic_filter(tmp_path: Path) -> None:
    server = Server(Proxy())
    rewrites, summary = run(tmp_path, server, ragtruth.QA, 200)
    assert summary["accepted"] == len(rewrites) == 4
    assert not summary["too_many_skipped"]
    assert all("relevance" not in q for q in server.queries)


def test_citations_go_before_the_end_of_each_sentence() -> None:
    text = 'He said "stop." Then it left!\n- a list item'
    sentences = ['He said "stop."', "Then it left!", "- a list item"]
    assert pb13.tagged(text, sentences, ["S1", "S2"]) == (
        'He said "stop [S1] [S2]." Then it left [S1] [S2]!\n- a list item [S1] [S2]'
    )
    with pytest.raises(ValueError):
        pb13.tagged(text, ["absent"], ["S1"])


def test_clauses_copy_the_server() -> None:
    rust = (ROOT / "crates" / "lumen-verify" / "src" / "claims.rs").read_text(encoding="utf-8")
    assert f'Regex::new(r"{pb13.CLAUSE.pattern}")' in rust
    assert pb13.clauses("The cache is kept on disk, and it is cleared at start.") == [
        "The cache is kept on disk",
        "it is cleared at start",
    ]
    assert pb13.clauses("The cache is kept on disk, and no more.") == []


def test_a_claim_is_new_only_if_neither_the_evidence_nor_the_original_has_it() -> None:
    item = {
        "id": "1:0",
        "source_id": "s",
        "task": "QA",
        "original": "It is red [S1].",
        "rewrite": "The door is painted red, and the roof is painted blue [S1].",
        "passages": [["S1", "The door is red."]],
    }
    rows = pb13.judge_rows([item])
    assert [r["id"].split("|", 1)[1] for r in rows] == [
        "0|evidence",
        "0|original",
        "1|evidence",
        "1|original",
        "2|evidence",
        "2|original",
    ]
    scores = dict.fromkeys((r["id"] for r in rows), 0.9)
    scores["1:0|2|evidence"] = 0.1
    assert pb13.shares([item], scores)["no_new_unsupported_claim"] == 1.0
    scores["1:0|2|original"] = 0.1
    assert pb13.shares([item], scores) | {"sources": 0} == {
        "rewrites": 1,
        "sources": 0,
        "unscored": 0,
        "supported": 1.0,
        "no_new_unsupported_claim": 0.0,
    }
    del scores["1:0|1|original"]
    assert pb13.shares([item], scores)["supported"] == 0.0


def test_too_many_skipped_sentences_give_no_share() -> None:
    result = pb13.report([], {"too_many_skipped": True}, {})
    assert result["all"] is None
