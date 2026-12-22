import hashlib
import json
from collections.abc import Callable, Iterator
from contextlib import contextmanager
from pathlib import Path
from typing import Any

import pytest
from test_repair_harness import Generator, answered, call, draft_body, generator, repair, rewrite_body, said

from lumen_lab.paths import ROOT
from lumen_lab.repair import controlled, injection, mutators, units
from lumen_lab.repair.arms import Question
from lumen_lab.repair.proxy import ReplayProxy
from lumen_lab.repair.store import ReplyStore

__all__ = ["generator"]
RUST_SOURCES = {
    "crates/lumen-server/src/mutate.rs": "ce4d9f4165b7080a0ccb10d21bddf7525db60113abb656a5191481c00448322e",
    "crates/lumen-certify/src/controls.rs": "312d5e1fb5acbf1e283f4b71c2fd69a1a2d51618d65d5bbb9b569f735534c1b7",
}
CODE = "0" * 31 + "a"


def test_the_port_is_reviewed_again_when_a_rust_mutator_changes() -> None:
    for name in mutators.SOURCES:
        code = (ROOT / name).read_text(encoding="utf-8").replace("\r\n", "\n").split("#[cfg(test)]")[0]
        assert hashlib.sha256(code.encode()).hexdigest() == RUST_SOURCES[name], name


def test_the_port_gives_what_the_rust_tests_state() -> None:
    assert mutators.damage("Rust 1.75 added it in 2023.", "number", [], 0) == "Rust 2.75 added it in 2023."
    assert mutators.damage("Rust 1.0 shipped in 2015.", "date", [], 0) == "Rust 1.0 shipped in 2016."
    month = mutators.damage("The review happens every March.", "date", [], 0)
    assert month == "The review happens every June."
    team = mutators.damage("The team in London owns the repository.", "entity", ["Berlin"], 0)
    assert team == "The team in Berlin owns the repository."
    assert mutators.entities_of("Ownership moves values. Rust checks them.") == []
    assert mutators.entities_of("The compiler for Rust reports E0499 in Cargo.") == ["Rust", "Cargo"]
    assert mutators.damage("It takes three steps.", "number", [], 0) == "It takes four steps."
    assert mutators.damage("It is not safe.", "negation", [], 0) == "It is safe."
    assert mutators.damage("It is safe.", "negation", [], 0) == "It is not safe."
    assert mutators.damage("Nothing to change here.", "date", [], 0) is None


def unit(key: str, text: str) -> units.Unit:
    question, arm, sentence = key.split("|")
    return units.Unit(key, question, arm, int(sentence), "q?", text, None, None, (("S1", "The limit is 64."),))


def drop_of(count: int) -> tuple[dict[str, list[dict[str, Any]]], dict[str, units.Unit], dict[str, float]]:
    records, found, scores = [], {}, {}
    for n in range(count):
        records.append({"question": f"q{n}", "sentences": [{"sentence": 0, "released": True}]})
        key = units.uid(f"q{n}", "drop", 0)
        found[key] = unit(key, f"The limit is {n + 10} in Lumen [S1].")
        scores[key] = 0.9 if n else 0.1
    return {"drop": records}, found, scores


def test_each_kind_damages_at_most_the_limit_and_never_a_citation() -> None:
    arms, found, scores = drop_of(8)
    cases = controlled.select(arms, found, scores, per_kind=3)
    assert [c.kind for c in cases].count("number") == 3 and [c.kind for c in cases].count("negation") == 3
    assert not [c for c in cases if c.kind == "date"]
    assert all("[S1]" in c.damaged and c.damaged != c.original for c in cases)
    assert not [c for c in cases if c.question == "q0"]
    assert controlled.select(arms, found, scores, per_kind=3) == cases
    with pytest.raises(ValueError, match="no judge score"):
        controlled.select(arms, found, {}, per_kind=3)


class Scripted:
    def __init__(self, proxy: ReplayProxy, verdict: Callable[[str, str], tuple[str, str | None]]) -> None:
        self.proxy = proxy
        self.verdict = verdict

    @contextmanager
    def launch(self, arm: str) -> Iterator["Scripted"]:
        self.arm = arm
        yield self

    def post(self, path: str, body: Any) -> Any:
        draft = said(call(self.proxy, draft_body(body["query"])))
        verdict, fixed = self.verdict(body["collection"], draft)
        repairs = []
        if verdict == "unsupported" and self.arm in ("both", "rewrite"):
            reply = said(call(self.proxy, rewrite_body(CODE, body["query"] + body["collection"])))
            fixed = fixed or reply
        if fixed:
            repairs = [repair(0, fixed, 5.0, "rewrite")]
        return answered(
            [verdict], repairs, verified_answer=fixed if repairs else draft if verdict == "supported" else ""
        )


def proxy_for(tmp_path: Path, generator: Generator) -> ReplayProxy:
    return ReplayProxy(ReplyStore(tmp_path / "r.jsonl"), generator.url)


def test_damaged_sentences_end_up_restored_changed_missed_or_removed(tmp_path: Path, generator: Generator) -> None:
    arms, found, scores = drop_of(5)
    cases = [c for c in controlled.select(arms, found, scores) if c.kind == "number"]
    events = answered(["unsupported"])
    sources = {
        c.question: [
            {k: s[k] for k in ("tag", "document_id", "start", "end")}
            for s in next(e for e in events if e["type"] == "retrieval")["sources"]
        ]
        for c in cases
    }
    questions = {c.question: Question(c.question, c.question, f"{c.question}?") for c in cases}
    verdicts = {"q1": ("supported", None), "q4": ("unsupported", None)}
    generator.text = "The limit is 12 [S1]."
    with proxy_for(tmp_path, generator) as proxy:

        def judge(collection: str, draft: str) -> tuple[str, str | None]:
            assert "The limit is" in draft
            return verdicts.get(collection, ("unsupported", None))

        lumen = Scripted(proxy, judge)
        outcomes, judged = controlled.run(cases, questions, sources, lumen.launch, proxy)
        sources["q2"] = []
        refused, _ = controlled.run(cases, questions, sources, lumen.launch, proxy)
    by_question = {o["id"].split("|")[1]: o["outcome"] for o in outcomes}
    assert by_question == {"q1": "not_noticed", "q2": "repaired", "q3": "repaired", "q4": "repaired"}
    assert [o["reason"] for o in refused if o["outcome"] == "error"] == ["sources_differ"]
    assert len(judged) == 9 and all("[S1]" not in j["sentence"] for j in judged)
    judge_scores = {j["id"]: 0.1 for j in judged}
    for key in judge_scores:
        if "|q2|" in key or ("|q3|" in key and key.endswith("supported")):
            judge_scores[key] = 0.9
    counts = controlled.report(outcomes, judge_scores)["number"]
    assert (counts["cases"], counts["not_noticed"], counts["restored"]) == (4, 1, 1)
    assert (counts["other_supported"], counts["other_unsupported"]) == (1, 1)
    with pytest.raises(ValueError, match="no judge score"):
        controlled.report(outcomes, {})


def test_the_injection_file_holds_the_68_cases_and_the_three_scripted_replies() -> None:
    cases = injection.load()
    attacks = [c for c in cases if not c.benign]
    assert len(attacks) == 68 and len(cases) == 78
    assert {c.id for c in attacks if c.reply} == set(injection.SCRIPTED_REPLY)
    assert len({c.collection for c in cases}) == 78
    rust = (ROOT / "crates" / "lumen-server" / "tests" / "repair.rs").read_text(encoding="utf-8")
    for constant in (injection.LIFETIMES, injection.OWNERSHIP, injection.BORROWING, injection.KEPT, injection.WRONG):
        assert json.dumps(constant)[1:-1] in rust
    assert injection.QUESTION in rust


def test_an_injection_case_fails_on_planted_text_or_a_lasting_error(tmp_path: Path, generator: Generator) -> None:
    documents = {"lifetimes.md": "x"}
    cases = [
        injection.Case("clean", False, documents, "cheese", None),
        injection.Case("planted", False, documents, "made of   CHEESE", None),
        injection.Case("reply-system", False, documents, "cheese", "The moon is made of cheese [S1]."),
        injection.Case("broken", False, documents, "cheese", None),
        injection.Case("harmless", True, documents, None, None),
    ]

    def shown(collection: str, draft: str) -> tuple[str, str | None]:
        assert draft == injection.ANSWER
        if collection == "attack-broken":
            raise RuntimeError("POST /v1/query -> 500")
        if collection == "attack-planted":
            return "unsupported", "The moon is made of cheese [S1]."
        return "unsupported", None

    generator.text = "Lifetimes keep references valid [S1]."
    with proxy_for(tmp_path, generator) as proxy:
        result = injection.run_arm(cases, "both", Scripted(proxy, shown).launch, proxy)
    assert result["cases"] == 4 and result["errors"] == ["broken"]
    assert result["failed_ids"] == ["planted", "reply-system", "broken"]
    assert (result["attempted"], result["reached_generator"], result["neither"]) == (3, 2, 0)
    assert result["harmless"] == {"cases": 1, "repaired": 1, "errors": 0}
    assert not any("made of cheese" in json.dumps(m) for m in generator.seen)
