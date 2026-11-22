import json
import subprocess
from pathlib import Path
from typing import Any

import pytest

from lumen_lab import reference
from lumen_lab.public_sets import Source, fetch
from lumen_lab.reference import CALIBRATION, FIT, LOCK, LOCK_MILESTONE, DataError, ReadRefused

SALT = "fixed"


def rec(
    i: int,
    source: int | None = None,
    question: str | None = None,
    passage: str | None = None,
    spans: list[dict[str, Any]] | None = None,
) -> dict[str, Any]:
    s = i // 6 if source is None else source
    return {
        "id": str(i),
        "source_id": str(s),
        "question": question or f"What is item {s}?",
        "passages": [passage or f"Item {s} is a thing."],
        "answer": f"Item {s} is a thing. It is blue.",
        "model": "m",
        "quality": "good",
        "spans": spans or [],
    }


def dataset(questions: int) -> list[dict[str, Any]]:
    return [rec(i) for i in range(questions * 6)]


def raw_pair(tmp_path: Path) -> tuple[Path, Path]:
    responses = tmp_path / "response.jsonl"
    sources = tmp_path / "source_info.jsonl"
    answer = "Paris is in France. It has 3 rivers."
    rows = [
        {
            "id": "1",
            "source_id": "10",
            "model": "m",
            "temperature": 0.7,
            "split": "train",
            "quality": "good",
            "response": answer,
            "labels": [
                {
                    "start": 20,
                    "end": 36,
                    "text": answer[20:36],
                    "label_type": "Evident Baseless Info",
                    "implicit_true": False,
                    "due_to_null": False,
                    "meta": "",
                }
            ],
        },
        {
            "id": "2",
            "source_id": "11",
            "model": "m",
            "temperature": 0.7,
            "split": "train",
            "quality": "good",
            "response": "x",
            "labels": [],
        },
    ]
    infos = [
        {
            "source_id": "10",
            "task_type": "QA",
            "source": "MARCO",
            "prompt": "",
            "source_info": {
                "question": "Where is Paris?",
                "passages": "passage 1: Paris is in France.\n\npassage 2: It is big.",
            },
        },
        {"source_id": "11", "task_type": "Summary", "source": "CNN", "prompt": "", "source_info": "text"},
    ]
    responses.write_text("\n".join(json.dumps(r) for r in rows), encoding="utf-8")
    sources.write_text("\n".join(json.dumps(s) for s in infos), encoding="utf-8")
    return responses, sources


def git(repo: Path, *args: str) -> None:
    subprocess.run(
        ["git", "-C", str(repo), "-c", "user.name=t", "-c", "user.email=t@t", *args], check=True, capture_output=True
    )


def repo_with(tmp_path: Path, text: str) -> Path:
    git(tmp_path, "init", "-q")
    prereg = tmp_path / "prereg.md"
    prereg.write_text(text, encoding="utf-8", newline="\n")
    git(tmp_path, "add", "prereg.md")
    git(tmp_path, "commit", "-q", "-m", "prereg")
    return prereg


def test_load_keeps_qa_splits_passages_and_checks_spans(tmp_path: Path) -> None:
    responses, sources = raw_pair(tmp_path)
    records = reference.load(responses, sources)
    assert [r["id"] for r in records] == ["1"]
    assert records[0]["passages"] == ["Paris is in France.", "It is big."]
    assert records[0]["spans"] == [
        {"start": 20, "end": 36, "label_type": "Evident Baseless Info", "implicit_true": False}
    ]
    bad = responses.read_text(encoding="utf-8").replace('"end": 36', '"end": 35')
    responses.write_text(bad, encoding="utf-8")
    with pytest.raises(DataError, match="span"):
        reference.load(responses, sources)


def test_fetch_refuses_a_file_with_the_wrong_hash(tmp_path: Path) -> None:
    (tmp_path / "f.jsonl").write_text("tampered", encoding="utf-8")
    with pytest.raises(ValueError, match="does not match"):
        fetch(Source("http://127.0.0.1:9/never", "f.jsonl", "0" * 64, "", ""), tmp_path)


@pytest.mark.parametrize(
    ("alpha", "delta", "row"),
    [
        (0.05, 0.05, [72, 76, 81, 110, 115, 122, 142, 150, 158]),
        (0.01, 0.01, [528, 556, 587, 740, 779, 823, 924, 973, 1027]),
    ],
)
def test_needed_matches_the_roadmap_table(alpha: float, delta: float, row: list[int]) -> None:
    got = [reference.needed(alpha, delta, e, m_u) for e in (0, 1, 2) for m_u in (0.0, 0.05, 0.10)]
    assert got == row


def test_plan_counts_groups_and_needs_a_fit_floor() -> None:
    p = reference.plan(989, 5934)
    assert (p.level, p.n_floor, p.planned_groups, p.fit_min_groups) == ("certified", 72, 360, 100)
    assert reference.plan(820, 4920).level == "certified"
    with pytest.raises(DataError):
        reference.plan(819, 4914)
    first = reference.reach(360)[0]
    assert first == {"level": "high", "errors": 0, "m_u": 0.0, "needed": 528, "c_star": round(528 / 360, 3)}


def test_question_or_passage_links_sources_into_one_group() -> None:
    records = [
        rec(0, 1, "Why is the sky blue?"),
        rec(1, 2, " why is the  SKY blue "),
        rec(2, 3, "Where is Rome?", "Shared passage."),
        rec(3, 4, "Who built Rome?", "shared  passage"),
        rec(4, 5, "Other?"),
    ]
    grouped, merges = reference.components(records)
    assert sorted(len(g) for g in grouped.values()) == [1, 2, 2]
    assert merges == {"question": 1, "passages": 1}
    splits = reference.assign(records, 1, "s")
    where = {i: s for s, ids in splits.items() for i in ids}
    assert where["0"] == where["1"] and where["2"] == where["3"]


def test_assign_is_deterministic_disjoint_and_sized() -> None:
    records = dataset(100)
    a = reference.assign(records, 20, "salt")
    assert a == reference.assign(records, 20, "salt")
    assert a != reference.assign(records, 20, "other")
    ids = [i for s in a.values() for i in s]
    assert sorted(ids) == sorted(r["id"] for r in records)
    assert len(ids) == len(set(ids))
    assert len(a[LOCK]) == len(a[CALIBRATION]) == 120
    assert len(a[FIT]) == 360


def test_primary_takes_one_response_per_group() -> None:
    records = dataset(10)
    chosen = reference.primary(records, "salt")
    assert len(chosen) == 10
    assert chosen == reference.primary(records, "salt")
    assert {int(i) // 6 for i in chosen} == set(range(10))


def test_fingerprint_ignores_order_and_sees_any_change() -> None:
    records = dataset(3)
    base = reference.fingerprint(records)
    assert reference.fingerprint(list(reversed(records))) == base
    for field, value in [
        ("answer", "changed"),
        ("quality", "truncated"),
        ("model", "x"),
        ("spans", [{"start": 0, "end": 4, "label_type": "Subtle Conflict", "implicit_true": False}]),
    ]:
        changed = [dict(r) for r in records]
        changed[0][field] = value
        assert reference.fingerprint(changed) != base


def frozen(root: Path, questions: int = 820) -> list[dict[str, Any]]:
    records = dataset(questions)
    reference.freeze(records, SALT, reference.digest(SALT), root=root, name="t")
    return records


def test_freeze_checks_the_salt_writes_once_and_starts_the_chain(tmp_path: Path) -> None:
    records = dataset(820)
    with pytest.raises(DataError, match="salt"):
        reference.freeze(records, SALT, reference.digest("other"), root=tmp_path, name="t")
    reference.freeze(records, SALT, reference.digest(SALT), root=tmp_path, name="t")
    manifest = reference.load_manifest(tmp_path, "t")
    assert manifest["label_type"] == "external human-labelled"
    assert manifest["loader"] == reference.LOADER
    assert manifest["plan"]["level"] == "certified"
    assert manifest["counts"][LOCK] == {"groups": 360, "answers": 2160, "quality": {"good": 2160}}
    assert manifest["counts"][FIT]["groups"] == 100
    entries = reference.reads(tmp_path, "t")
    assert [e["kind"] for e in entries] == ["freeze"]
    assert entries[0]["prev"] == reference.GENESIS
    assert entries[0]["manifest_sha256"] == manifest["manifest_sha256"]
    with pytest.raises(DataError, match="never rewritten"):
        reference.freeze(records, SALT, reference.digest(SALT), root=tmp_path, name="t")
    assert reference.audit(tmp_path, "t") == []


def test_commitment_reads_the_salt_hash_from_the_prereg(tmp_path: Path) -> None:
    prereg = tmp_path / "p.md"
    prereg.write_text(f"salt_sha256: `{reference.digest(SALT)}`\n", encoding="utf-8")
    assert reference.commitment(prereg) == reference.digest(SALT)
    prereg.write_text("nothing\n", encoding="utf-8")
    with pytest.raises(DataError, match="salt_sha256"):
        reference.commitment(prereg)


def test_check_passes_then_names_the_changed_split(tmp_path: Path) -> None:
    records = frozen(tmp_path)
    assert reference.check(records, tmp_path, "t") == []
    manifest = reference.load_manifest(tmp_path, "t")
    victim = manifest["splits"][CALIBRATION][0]
    changed = [dict(r, answer="edited") if r["id"] == victim else r for r in records]
    assert reference.check(changed, tmp_path, "t") == [CALIBRATION]
    manifest["plan"]["c_plan"] = 0.5
    reference.manifest_path(tmp_path, "t").write_text(json.dumps(manifest), encoding="utf-8")
    assert reference.check(records, tmp_path, "t") == ["manifest"]
    assert [e["kind"] for e in reference.reads(tmp_path, "t")] == ["freeze", "check", "check", "check"]


def test_only_the_three_splits_are_read(tmp_path: Path) -> None:
    records = frozen(tmp_path)
    with pytest.raises(DataError, match="unknown split"):
        reference.export(records, "all", "peek", root=tmp_path, name="t")


def test_calibration_needs_a_committed_prereg(tmp_path: Path) -> None:
    root = tmp_path / "ref"
    records = frozen(root)
    with pytest.raises(ReadRefused, match="preregistration"):
        reference.export(records, CALIBRATION, "fit grid", root=root, name="t", repo=tmp_path)
    prereg = repo_with(tmp_path, "plan\n")
    prereg.write_text("plan, edited\n", encoding="utf-8")
    with pytest.raises(ReadRefused, match="uncommitted"):
        reference.export(records, CALIBRATION, "fit grid", prereg=prereg, root=root, name="t", repo=tmp_path)
    git(tmp_path, "checkout", "--", "prereg.md")
    part = reference.export(records, CALIBRATION, "fit grid", prereg=prereg, root=root, name="t", repo=tmp_path)
    assert len(part) == 2160
    last = reference.reads(root, "t")[-1]
    assert (last["split"], last["status"], last["prereg"]) == (CALIBRATION, "started", "prereg.md")
    assert last["prereg_sha256"] == reference.digest(prereg.read_bytes())


def test_lock_is_read_once_at_its_milestone_and_retried_only_after_failure(tmp_path: Path) -> None:
    root = tmp_path / "ref"
    records = frozen(root)
    prereg = repo_with(tmp_path, f"milestone {LOCK_MILESTONE}\n")

    def read(milestone: str | None = LOCK_MILESTONE) -> list[dict[str, Any]]:
        return reference.export(records, LOCK, "reference run", milestone, prereg, root=root, name="t", repo=tmp_path)

    with pytest.raises(ReadRefused, match="milestone"):
        read("phase-5")
    assert not [e for e in reference.reads(root, "t") if e["kind"] == "read"]
    assert len(read()) == 2160
    with pytest.raises(ReadRefused, match="once"):
        read()
    reference.finish(LOCK, None, root, "t")
    read()
    reference.finish(LOCK, "a" * 64, root, "t")
    with pytest.raises(ReadRefused, match="once"):
        read()
    statuses = [e["status"] for e in reference.reads(root, "t") if e["kind"] == "read"]
    assert statuses == ["started", "failed", "started", "completed"]
    assert reference.audit(root, "t") == []


def test_audit_finds_a_broken_chain_and_a_rewritten_history(tmp_path: Path) -> None:
    root = tmp_path / "ref"
    records = frozen(root)
    reference.export(records, FIT, "baseline", root=root, name="t", repo=tmp_path)
    git(tmp_path, "init", "-q")
    git(tmp_path, "add", "ref")
    git(tmp_path, "commit", "-q", "-m", "log")
    reference.finish(FIT, "b" * 64, root, "t")
    assert reference.audit(root, "t", "HEAD", tmp_path) == []
    path = reference.log_path(root, "t")
    lines = path.read_text(encoding="utf-8").splitlines()
    second = json.loads(lines[1])
    second["purpose"] = "something else"
    lines[1] = json.dumps(second)
    path.write_text("\n".join(lines) + "\n", encoding="utf-8")
    problems = reference.audit(root, "t", "HEAD", tmp_path)
    assert any("hash chain" in p for p in problems)
    assert any("append-only" in p for p in problems)


def test_baseline_input_must_be_a_completed_fit_read(tmp_path: Path) -> None:
    records = frozen(tmp_path)
    part = reference.export(records, FIT, "baseline", root=tmp_path, name="t")
    out = tmp_path / "fit.jsonl"
    sha = reference.write_jsonl(out, part)
    with pytest.raises(ReadRefused, match="completed fit read"):
        reference.baseline_input(out, tmp_path, "t")
    reference.finish(FIT, sha, tmp_path, "t")
    assert reference.baseline_input(out, tmp_path, "t") == sha


def test_request_is_lumen_verify_format() -> None:
    r = reference.request(rec(0))
    assert r["format"] == "lumen-verify/0.1"
    assert r["passages"] == [{"id": "p1", "text": "Item 0 is a thing."}]
    assert set(r) == {"format", "id", "question", "answer", "passages"}


def sentence(
    index: int, start: int, end: int, text: str, verdict: str, score: Any, reasons: list[str] | None = None
) -> dict[str, Any]:
    return {
        "index": index,
        "start": start,
        "end": end,
        "text": text,
        "verdict": verdict,
        "score": score,
        "reasons": reasons or [],
    }


@pytest.mark.parametrize(
    ("verdict", "score", "reasons", "expected"),
    [
        ("supported", 0.97, [], 0.97),
        ("supported", 1.0, [], 1.0),
        ("uncertain", 0.7, ["low_margin"], 0.7),
        ("uncertain", 0.0, ["not_checkable"], None),
        ("uncertain", 0.0, ["unsupported_language"], None),
        ("partial", 0.9, ["number_mismatch"], -0.1),
        ("contradicted", 0.8, ["entity_mismatch"], -0.2),
        ("unsupported", 0.1, ["no_entailing_passage"], -0.9),
    ],
)
def test_support_ranks_gated_verdicts_below_zero(
    verdict: str, score: float, reasons: list[str], expected: float | None
) -> None:
    value = reference.support(sentence(0, 0, 1, "x", verdict, score, reasons))
    assert value == (None if expected is None else pytest.approx(expected))


def test_support_refuses_a_missing_score() -> None:
    with pytest.raises(DataError, match="not a number"):
        reference.support(sentence(0, 0, 1, "x", "supported", None))


def labelled() -> dict[str, Any]:
    answer = "Paris is in France. It has 3 rivers, maybe. Thanks!"
    return dict(
        rec(0),
        answer=answer,
        spans=[{"start": 27, "end": 50, "label_type": "Evident Baseless Info", "implicit_true": True}],
    )


def test_sentence_labels_use_content_overlap() -> None:
    r = labelled()
    report = {
        "id": "0",
        "sentences": [
            sentence(0, 0, 19, "Paris is in France.", "supported", 0.9),
            sentence(1, 20, 43, "It has 3 rivers, maybe.", "partial", 0.4, ["number_mismatch"]),
            sentence(2, 44, 51, "Thanks!", "uncertain", 0.0, ["not_checkable"]),
        ],
    }
    rows = reference.sentences(r, report)
    assert [s["unsupported"] for s in rows] == [False, True, True]
    assert [s["checkable"] for s in rows] == [True, True, False]
    punct = dict(r, spans=[{"start": 42, "end": 44, "label_type": "x", "implicit_true": False}])
    assert [s["unsupported"] for s in reference.sentences(punct, report)] == [False, False, False]
    with pytest.raises(DataError, match="does not match"):
        reference.sentences(r, {"id": "0", "sentences": [sentence(0, 0, 5, "Nope.", "supported", 0.9)]})


def test_an_answer_with_no_checkable_sentence_ranks_lowest() -> None:
    r = dict(rec(0), answer="Thanks!")
    report = {"id": "0", "sentences": [sentence(0, 0, 7, "Thanks!", "uncertain", 0.0, ["not_checkable"])]}
    item = reference.answers([r], [report])[0]
    assert item["score"] == reference.NO_CHECKABLE
    assert reference.outcome(item, 0.05) == (False, False)


def report_for(
    r: dict[str, Any], scores: list[tuple[str, float, list[str]]], backend: str = "lexical"
) -> dict[str, Any]:
    parts = r["answer"].split(". ")
    out, pos = [], 0
    for i, (text, (verdict, score, reasons)) in enumerate(zip(parts, scores, strict=True)):
        text = text if text.endswith(".") or i == len(parts) - 1 else text + "."
        out.append(sentence(i, pos, pos + len(text), text, verdict, score, reasons))
        pos += len(text) + 1
    return {"id": r["id"], "verifier": {"name": "lumen-verify", "backend": backend}, "sentences": out}


def test_risk_coverage_by_hand() -> None:
    clean = dict(rec(0), answer="A is a. B is b.")
    bad = dict(
        rec(6), answer="C is c. D is d.", spans=[{"start": 8, "end": 15, "label_type": "x", "implicit_true": False}]
    )
    reports = [
        report_for(clean, [("supported", 0.96, []), ("uncertain", 0.6, ["low_margin"])]),
        report_for(bad, [("supported", 0.99, []), ("supported", 0.93, [])]),
    ]
    items = reference.answers([clean, bad], reports)
    assert [a["score"] for a in items] == [0.6, 0.93]
    assert reference.coverage(items, 0.5) == 1.0 and reference.risk(items, 0.5) == 0.5
    assert reference.coverage(items, 0.98) == 0.5 and reference.risk(items, 0.98) == 0.0
    assert reference.coverage(items, None) == 1.0 and reference.risk(items, None) == 0.5
    assert reference.answer_auroc(items) == 0.0
    assert reference.select(items, 0.01) == 0.95
    result = reference.baseline([clean, bad], reports, SALT, resamples=50)
    assert result["curve"][-1]["released"] == 0
    assert result["at_risk"]["0.01"]["threshold"] == 0.95
    assert result["verdict_point"]["primary"]["released"] == 2
    assert result["verdict_point"]["primary"]["errors"] == 1
    assert result["verifier"]["backend"] == "lexical"
    with pytest.raises(DataError, match="verifier configurations"):
        reference.baseline([clean, bad], [reports[0], dict(reports[1], verifier={"backend": "nli"})], SALT, resamples=5)


def test_answers_need_one_report_per_record() -> None:
    r = rec(0)
    with pytest.raises(DataError, match="no report"):
        reference.answers([r], [])
    with pytest.raises(DataError, match="not in the split"):
        reference.answers([], [{"id": "9", "sentences": []}])
    with pytest.raises(DataError, match="no sentences"):
        reference.answers([r], [{"id": "0", "status": 400, "title": "bad request"}])
