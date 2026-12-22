from pathlib import Path

import pytest

from lumen_lab.pii import score
from lumen_lab.pii import tagger_joined as joined
from lumen_lab.pii.score import Doc, Found, Gold
from lumen_lab.pii.tagger_quality import figures

SMALL = {
    "primary": 0.97,
    "g_precision": 0.99,
    "tab_precision": 0.91,
    "trap_fp_per_1000": 0.0,
    "name": 0.80,
    "address": 0.97,
    "foreign": 0.60,
}
BETTER = SMALL | {"name": 0.90, "foreign": 0.80}


def test_joined_spans_cover_what_either_covers() -> None:
    one: list[Found] = [(0, 5, 0.9, "n")]
    other: list[Found] = [(3, 9, 0.9, "a"), (20, 22, 0.9, "n")]
    covered = score.mask([s[:2] for s in joined.join(one, other)])
    assert covered == score.mask([s[:2] for s in one]) | score.mask([s[:2] for s in other])


def test_a_gain_without_a_loss_passes() -> None:
    assert joined.decide(BETTER, SMALL, [])["passes"]


@pytest.mark.parametrize(
    "change",
    [
        {"name": 0.84},
        {"foreign": 0.64},
        {"address": 0.9699},
        {"primary": 0.9699},
        {"g_precision": 0.8499},
        {"tab_precision": 0.8499},
        {"trap_fp_per_1000": 10.1},
    ],
)
def test_each_condition_can_fail_alone(change: dict[str, float]) -> None:
    result = joined.decide(BETTER | change, SMALL, [])
    assert not result["passes"]
    assert sum(not ok for ok in result["checks"].values()) == 1


def test_a_failed_floor_fails() -> None:
    assert not joined.decide(BETTER, SMALL, ["email"])["passes"]


def test_another_file_is_refused(tmp_path: Path) -> None:
    (tmp_path / "spans.json").write_text("{}", encoding="utf-8")
    with pytest.raises(ValueError, match="stored file"):
        joined.check(tmp_path / "spans.json", "0" * 64)


def sample() -> list[score.Prepared]:
    docs = []
    for i in range(12):
        half, stratum = ("tab", "en") if i % 3 == 0 else ("g", "de" if i % 3 == 1 else "en")
        entities = (Gold("name", ((0, 4),)), Gold("address", ((5, 9),)), Gold("name", ((10, 14),), direct=False))
        docs.append(Doc(str(i), half, stratum, "anna road omar rest", entities, ((0, 4), (5, 9), (10, 14)), ()))
    return [score.prepare(d) for d in docs]


def table(docs: list[score.Prepared], spans: list[Found]) -> tuple[joined.Table, list[score.DocScore]]:
    scores = score.score_all(docs, {d.doc.id: spans for d in docs})
    return joined.Table(scores, docs), scores


def test_the_table_gives_the_figures_of_the_report() -> None:
    found, scores = table(sample(), [(0, 4, 0.9, "n"), (15, 17, 0.9, "n")])
    known = figures(score.report(scores) | {"g": score.report(scores)["g"] | {"trap_fp_per_1000": 0.0}})
    assert joined.agrees(found, known)
    assert not joined.agrees(found, known | {"tab_precision": 0.5})
    assert set(known) - set(found.observed()) == {"trap_fp_per_1000"}


def test_harmless_characters_are_counted_per_1000_letters_and_digits() -> None:
    docs = sample()
    wide, _ = table(docs, [(0, 4, 0.9, "n"), (15, 17, 0.9, "n")])
    narrow, _ = table(docs, [(0, 4, 0.9, "n")])
    found = joined.compare(wide, narrow, draws=600)
    for part in ("g", "tab", "foreign"):
        row = found[f"{part}_harmless_per_1000"]
        assert row["difference"] == pytest.approx(1000 * 2 / 16)
        assert row["low"] == pytest.approx(row["high"]) == pytest.approx(row["difference"])
    assert found["g_precision"]["difference"] == pytest.approx(4 / 6 - 1)
    assert found["name"]["difference"] == 0


def test_the_interval_is_paired_repeatable_and_holds_the_difference() -> None:
    docs = sample()
    spans: dict[str, list[Found]] = {d.doc.id: [(0, 4, 0.9, "n")] if int(d.doc.id) % 2 else [] for d in docs}
    some = joined.Table(score.score_all(docs, spans), docs)
    none, _ = table(docs, [(5, 9, 0.9, "a")])
    first = joined.compare(some, none, draws=600)
    assert first == joined.compare(some, none, draws=600)
    row = first["foreign"]
    assert row["low"] < row["high"]
    assert row["low"] <= row["difference"] <= row["high"]
    assert all(v["low"] == v["high"] == 0 for v in joined.compare(some, some, draws=600).values())
