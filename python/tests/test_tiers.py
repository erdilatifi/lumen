from pathlib import Path
from typing import Any

import pytest

from lumen_lab import tiers


def case(i: int, doc: str | None) -> dict[str, Any]:
    gold = [{"document_id": doc, "start": 0, "end": 5}] if doc else []
    return {"id": f"c{i}", "question": f"q{i}", "gold_spans": gold}


@pytest.fixture
def cases(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> list[dict[str, Any]]:
    monkeypatch.setattr(tiers, "SPLITS", tmp_path)
    return [case(i, f"d{i % 40}") for i in range(400)] + [case(400 + i, None) for i in range(40)]


def test_groups_join_documents_shared_by_a_case() -> None:
    linked = {"id": "x", "question": "q", "gold_spans": [{"document_id": "a"}, {"document_id": "b"}]}
    grouped = tiers.groups([case(1, "a"), case(2, "b"), linked, case(3, "c")])
    assert sorted(len(g) for g in grouped.values()) == [1, 3]


def test_assign_keeps_documents_in_one_tier_and_caps_sizes(cases: list[dict[str, Any]]) -> None:
    out = tiers.assign(cases, needed=1000, salt="s")
    by_id = {c["id"]: c for c in cases}
    seen: dict[str, str] = {}
    for tier, ids in out.items():
        for i in ids:
            for span in by_id[i]["gold_spans"]:
                assert seen.setdefault(span["document_id"], tier) == tier
    assert sum(len(ids) for ids in out.values()) == len(cases)
    assert sum(tiers.answerable(by_id[i]) for i in out[tiers.SEALED]) <= 400 * tiers.MAX_SHARE + 10
    assert out[tiers.DEV]


def test_a_group_larger_than_a_tier_goes_to_dev() -> None:
    shared = [case(i, "big") for i in range(300)]
    rest = [case(300 + i, f"d{i}") for i in range(300)]
    out = tiers.assign(shared + rest, needed=1000, salt="s")
    target = int(600 * tiers.MAX_SHARE)
    assert {f"c{i}" for i in range(300)} <= set(out[tiers.DEV])
    for tier in (tiers.SEALED, tiers.CONFIRM):
        assert 0 < len(out[tier]) <= target + target * tiers.OVERFILL


def test_scarce_groups_are_shared_between_held_out_tiers() -> None:
    shared = [case(i, "big") for i in range(200)]
    rest = [case(200 + i, f"d{i}") for i in range(60)]
    out = tiers.assign(shared + rest, needed=1000, salt="s")
    assert abs(len(out[tiers.SEALED]) - len(out[tiers.CONFIRM])) <= 1
    assert len(out[tiers.CONFIRM]) > 0


def test_frozen_split_enforces_reads(cases: list[dict[str, Any]]) -> None:
    tiers.freeze(cases, "s-g1", sigma=0.3, delta=0.2)
    with pytest.raises(tiers.ReadRefused):
        tiers.freeze(cases, "s-g1", sigma=0.3, delta=0.2)
    assert tiers.open_tier("s-g1", tiers.DEV, cases, "t", None, None)
    assert tiers.open_tier("s-g1", tiers.DEV, cases, "t", None, None)
    tiers.open_tier("s-g1", tiers.CONFIRM, cases, "t", "a", None)
    with pytest.raises(tiers.ReadRefused):
        tiers.open_tier("s-g1", tiers.CONFIRM, cases, "t", "a", None)
    with pytest.raises(tiers.ReadRefused):
        tiers.open_tier("s-g1", tiers.SEALED, cases, "t", None, None)
    tiers.open_tier("s-g1", tiers.SEALED, cases, "t", None, "M9")
    tiers.open_tier("s-g1", tiers.SEALED, cases, "t", None, "M10")
    with pytest.raises(tiers.ReadRefused, match="new split"):
        tiers.open_tier("s-g1", tiers.SEALED, cases, "t", None, "M11")
    assert len(tiers.reads("s-g1")) == 5


def test_changed_cases_are_refused(cases: list[dict[str, Any]]) -> None:
    manifest = tiers.freeze(cases, "s-g1", sigma=0.3, delta=0.2)
    edited = [{**c, "question": "changed"} if c["id"] == manifest.cases[tiers.CONFIRM][0] else c for c in cases]
    with pytest.raises(tiers.ReadRefused, match="changed"):
        tiers.open_tier("s-g1", tiers.CONFIRM, edited, "t", "a", None)
    assert tiers.reads("s-g1") == []
