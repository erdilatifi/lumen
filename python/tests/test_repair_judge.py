import hashlib
import json
import re
from collections.abc import Sequence
from pathlib import Path
from typing import Any

import pytest

from lumen_lab import reference, tiers
from lumen_lab.paths import ROOT
from lumen_lab.repair import judge, judge_error, known, ragtruth


def row(key: str, sentence: str, passages: list[list[str]] | None = None) -> dict[str, Any]:
    cited = [["S1", "first"], ["S2", "second"]] if passages is None else passages
    return {"id": key, "question": key.split("|")[0], "passages": cited, "sentence": sentence}


def test_the_judge_scores_cited_text_and_counts_a_lasting_failure_per_row() -> None:
    seen: list[list[str]] = []

    def score(docs: list[str], claims: list[str]) -> Sequence[float]:
        seen.append(claims)
        if "bad" in claims:
            raise RuntimeError("out of memory")
        assert docs[0] == "first\n\nsecond"
        return [0.9] * len(claims)

    rows = [row("q1|drop|0", "good"), row("q2|drop|0", "bad"), row("q3|drop|0", "uncited", [])]
    scores, failures = judge.score_rows(rows, score)
    assert scores == [{"id": "q1|drop|0", "score": 0.9}, {"id": "q3|drop|0", "score": 0.0}]
    assert failures == [{"question": "q2", "step": "judge", "reason": "RuntimeError"}]
    assert seen.count(["bad"]) == judge.TRIES
    with pytest.raises(ValueError, match="share an id"):
        judge.score_rows([row("a", "x"), row("a", "y")], score)


def test_only_the_pinned_weights_are_loaded(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    snapshot = tmp_path / "models--lytang--MiniCheck-Flan-T5-Large" / "snapshots" / judge.REVISION
    snapshot.mkdir(parents=True)
    (snapshot / judge.WEIGHTS).write_bytes(b"not the model")
    with pytest.raises(ValueError, match="not the pinned"):
        judge.verify(tmp_path)
    monkeypatch.setattr(judge, "SHA256", hashlib.sha256(b"not the model").hexdigest())
    assert judge.verify(tmp_path) == snapshot
    assert (snapshot.parent.parent / "refs" / "main").read_text() == judge.REVISION
    (snapshot / "model.safetensors").write_bytes(b"x")
    with pytest.raises(ValueError, match="other than the pinned"):
        judge.verify(tmp_path)
    monkeypatch.delenv("HF_HUB_OFFLINE", raising=False)
    with pytest.raises(RuntimeError, match="HF_HUB_OFFLINE"):
        judge.load(tmp_path)


def test_the_judge_requirements_pin_the_preregistered_code_and_weights() -> None:
    requirements = (ROOT / "benchmarks" / "repair" / "requirements-judge.txt").read_text(encoding="utf-8")
    prereg = (ROOT / "docs" / "prereg" / "2026-12-22-repair.md").read_text(encoding="utf-8")
    assert judge.CODE_COMMIT in requirements
    for pinned in (judge.REVISION, judge.SHA256, judge.CODE_COMMIT):
        assert pinned in prereg


def claims() -> list[dict[str, Any]]:
    return [
        {"dataset": subset, "doc": "d", "claim": f"{subset} {n}", "label": n % 2}
        for subset in (*judge_error.SUBSETS, judge_error.EXCLUDED)
        for n in range(120)
    ]


def test_the_judge_error_takes_100_claims_a_subset_and_none_from_ragtruth() -> None:
    inputs, labels = judge_error.sample(claims())
    assert len(inputs) == len(labels) == 1000 and judge_error.sample(claims()) == (inputs, labels)
    assert not [r for r in inputs if judge_error.EXCLUDED in r["sentence"]]
    right = {r["id"]: float(r["label"]) for r in labels}
    perfect = judge_error.report(labels, right, draws=200)
    assert perfect["pooled"]["balanced_accuracy"] == {"value": 1.0, "low": 1.0, "high": 1.0}
    everything = judge_error.report(labels, dict.fromkeys(right, 1.0), draws=200)["pooled"]
    assert everything["balanced_accuracy"]["value"] == 0.5
    assert everything["accepted_unsupported"]["accepted"] == everything["accepted_unsupported"]["claims"]
    assert everything["accepted_supported"]["low"] > 0.98
    with pytest.raises(ValueError, match="no judge score"):
        judge_error.report(labels, {}, draws=10)
    with pytest.raises(ValueError, match="subsets"):
        judge_error.sample([r for r in claims() if r["dataset"] != "Wice"])


def test_a_read_of_the_judge_error_is_logged(tmp_path: Path) -> None:
    log = tmp_path / "reads.jsonl"
    judge_error.log_read(log)
    entry = json.loads(log.read_text(encoding="utf-8"))
    assert (entry["tier"], entry["milestone"]) == ("dev", "stage-4")
    assert re.fullmatch(r"\d{4}-\d{2}-\d{2}", entry["at"])


class Server:
    def __init__(self, cases: dict[str, list[dict[str, Any]]]) -> None:
        self.eval_sets = cases

    def get(self, path: str, **params: Any) -> Any:
        if path == "/v1/eval-sets":
            return [{"id": name, "name": name} for name in self.eval_sets]
        return self.eval_sets[path.removeprefix("/v1/eval-sets/").removesuffix("/cases")]


def test_the_export_holds_only_dev_questions_and_logs_the_read(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(tiers, "SPLITS", tmp_path)
    cases = {}
    for _, name, split, count in known.SETS:
        listed = [
            {"id": f"{name}-{n}", "question": f"{name} {n}?", "kind": "factual", "stale": False, "gold_spans": []}
            for n in range(count * 3)
        ]
        cases[name] = listed
        members = {tiers.DEV: [c["id"] for c in listed[:count]]}
        members |= {tiers.CONFIRM: [c["id"] for c in listed[count:]], tiers.SEALED: []}
        by_id = {c["id"]: c for c in listed}
        hashes = {tier: tiers.fingerprint([by_id[i] for i in ids]) for tier, ids in members.items()}
        manifest = tiers.Manifest(split, "s", 0.3, 0.05, 1, 0, members, hashes)
        tiers.path(split).write_text(json.dumps(manifest.__dict__), encoding="utf-8")
    rows = known.export(Server(cases))
    assert len(rows) == 295 and {r["set"] for r in rows} == {"K"}
    assert all(int(r["id"].rsplit("-", 1)[1]) < 199 for r in rows)
    assert [r["tier"] for r in tiers.reads("rmcp-synth-300-g4")] == ["dev"]
    cases["rmcp-synth-300"][0]["question"] = "changed?"
    with pytest.raises(tiers.ReadRefused, match="changed"):
        known.export(Server(cases))


def made_up(tmp_path: Path) -> tuple[Path, Path, dict[str, list[str]]]:
    def source(key: str, task: str, passages: str) -> dict[str, Any]:
        info: Any = {"question": f"question {key}?", "passages": passages} if task == "QA" else f"text of {key}"
        return {"source_id": key, "task_type": task, "source_info": info}

    def response(key: str, of: str, split: str = "train") -> dict[str, Any]:
        return {"id": key, "source_id": of, "split": split, "response": f"answer {key}", "labels": ["secret"]}

    sources = [source(k, "QA", f"passage 1:{p}") for k, p in zip("abcdefg", "abcddfg", strict=True)]
    sources += [source("s", "Summary", ""), source("t", "Summary", "")]
    responses = [response("fit", "a"), response("lock", "b"), response("cal", "c")]
    responses += [response("mixed-train", "d"), response("linked-test", "e", "test"), response("unlisted", "f")]
    responses += [response("fit2", "g"), response("sum", "s"), response("sum-test", "t", "test")]
    info, answers = tmp_path / "source.jsonl", tmp_path / "response.jsonl"
    info.write_text("".join(json.dumps(r) + "\n" for r in sources), encoding="utf-8")
    answers.write_text("".join(json.dumps(r) + "\n" for r in responses), encoding="utf-8")
    splits = {
        reference.LOCK: ["lock"],
        reference.CALIBRATION: ["cal"],
        reference.FIT: ["fit", "mixed-train", "linked-test", "fit2"],
    }
    return answers, info, splits


def test_reserved_test_and_unlisted_rows_are_refused_and_stop_the_run(tmp_path: Path) -> None:
    answers, info, splits = made_up(tmp_path)
    allowed = ragtruth.allow(answers, info, splits)
    assert sorted(allowed.responses) == ["fit", "fit2", "sum"]
    allowed.check(["fit", "sum"])
    for response, reason in (
        ("lock", "reserved group \\(lock\\)"),
        ("cal", "reserved group \\(calibration\\)"),
        ("linked-test", "test response"),
        ("mixed-train", "not wholly fit and train"),
        ("unlisted", "unlisted QA"),
        ("sum-test", "test response"),
        ("never-seen", "unlisted"),
    ):
        with pytest.raises(ragtruth.Stop, match=reason):
            allowed.check(["fit", response])
    with pytest.raises(ragtruth.Stop):
        list(ragtruth.texts(answers, info, allowed, {"lock": "b"}))


def test_only_allowed_responses_give_text_and_half_b_is_fixed_by_the_hash(tmp_path: Path) -> None:
    answers, info, splits = made_up(tmp_path)
    allowed = ragtruth.allow(answers, info, splits)
    got = list(ragtruth.texts(answers, info, allowed, allowed.responses))
    assert sorted(r["id"] for r in got) == ["fit", "fit2", "sum"] and "secret" not in json.dumps(got)
    summary = next(r for r in got if r["id"] == "sum")
    assert summary["question"] == ragtruth.QUESTIONS["Summary"] and summary["source"] == "text of s"
    a, b = allowed.part("A"), allowed.part()
    assert set(a) | set(b) == set(allowed.responses) and not set(a) & set(b)
    ordered = sorted(["a", "g"], key=lambda n: hashlib.sha256(f"13:{n}".encode()).hexdigest())
    assert [r for r, s in b.items() if s in ("a", "g")] == [r for r, s in allowed.responses.items() if s == ordered[1]]


def test_a_line_separator_inside_a_passage_does_not_split_an_input_row(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    seen: list[dict[str, Any]] = []

    def fake(rows: list[dict[str, Any]], scorer: Any) -> tuple[list[dict[str, Any]], list[dict[str, Any]]]:
        seen.extend(rows)
        return [], []

    monkeypatch.setattr(judge, "load", lambda cache: None)
    monkeypatch.setattr(judge, "score_rows", fake)
    row = {"id": "q|drop|0", "question": "q", "passages": [["one\u2028two\u0085three"]], "sentence": "s"}
    (tmp_path / "in.jsonl").write_text(json.dumps(row, ensure_ascii=False) + "\n", encoding="utf-8")
    judge.main(
        [
            "score",
            *("--cache", str(tmp_path)),
            *("--inputs", str(tmp_path / "in.jsonl")),
            *("--out", str(tmp_path / "out.jsonl")),
            *("--failures", str(tmp_path / "f.jsonl")),
        ]
    )
    assert seen == [row]
