import csv
import importlib.util
import json
from collections.abc import Sequence
from pathlib import Path
from typing import Any

import numpy as np
import pytest
from test_repair_harness import CODES, FakeLumen, Generator, generator, questions

from lumen_lab import labelpage
from lumen_lab.paths import ROOT
from lumen_lab.repair import decide, sheet, units
from lumen_lab.repair.arms import run_shard
from lumen_lab.repair.proxy import ReplayProxy
from lumen_lab.repair.report import Meta, Study, loose
from lumen_lab.repair.stats import Item, Row, estimate, newcombe_upper, powered, resample, sufficient
from lumen_lab.repair.store import ReplyStore
from lumen_lab.stats import ppi_mean

__all__ = ["CODES", "generator"]
FIXTURE = ROOT / "crates" / "lumen-stats" / "tests" / "fixtures" / "ppi.json"
CLEAN = {a: {"cases": 68, "failed": 0} for a in units.REPAIR_ARMS}


def coverage_module() -> Any:
    spec = importlib.util.spec_from_file_location("repair_coverage", ROOT / "benchmarks" / "repair" / "coverage.py")
    assert spec and spec.loader
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def totals(y: Sequence[float], labelled: Sequence[float], unlabelled: Sequence[float]) -> Any:
    pairs: list[tuple[float, float | None]] = [(f, v) for f, v in zip(labelled, y, strict=True)]
    return sufficient(pairs + [(f, None) for f in unlabelled])


def test_the_point_estimate_and_weight_match_the_reference_fixture_of_ppi_mean() -> None:
    cases = json.loads(FIXTURE.read_text(encoding="utf-8"))["cases"]
    assert cases
    for case in cases:
        theta, weight = powered(totals(case["y"], case["f_labelled"], case["f_unlabelled"]))
        assert float(theta) == pytest.approx(case["estimate"], abs=1e-9)
        assert float(weight) == pytest.approx(case["lambda"], abs=1e-9)


def test_on_independent_sentences_the_bootstrap_agrees_with_the_analytic_interval() -> None:
    rng = np.random.default_rng(1)
    supported = (rng.random(600) < 0.9).astype(float)
    judged = (rng.random(600) < np.where(supported == 1, 0.8, 0.3)).astype(float)
    everything = (rng.random(3000) < 0.75).astype(float)
    rows = [sufficient([(f, y)]) for f, y in zip(judged, supported, strict=True)]
    rows += [sufficient([(f, None)]) for f in everything]
    matrix = np.array(rows)
    theta, weight = powered(matrix.sum(axis=0))
    drawn, _ = powered(resample(matrix, ["docs"] * len(rows)))
    analytic = np.sqrt(weight**2 * everything.var() / 3000 + (supported - weight * judged).var() / 600)
    assert drawn.std() == pytest.approx(float(analytic), rel=0.07)
    assert drawn.mean() == pytest.approx(float(theta), abs=0.002)
    plain, _ = ppi_mean(everything, judged, supported)
    assert plain.low <= float(theta) <= plain.high


def test_the_bootstrap_resamples_each_collection_on_its_own_and_repeats_exactly() -> None:
    matrix = np.array([[1.0, 0.0]] * 3 + [[0.0, 1.0]] * 7)
    collections = ["a"] * 3 + ["b"] * 7
    drawn = resample(matrix, collections, draws=1200)
    assert (drawn == np.array([3.0, 7.0])).all()
    assert (resample(matrix, ["a"] * 10, draws=50) == resample(matrix, ["a"] * 10, draws=50)).all()
    assert resample(matrix, ["a"] * 10, draws=50).std() > 0


def test_intervals_cover_the_truth_on_clustered_questions() -> None:
    module = coverage_module()
    held = module.coverage((500, 0.4, 0.10, 0.20), 2.0, repeats=120, draws=800)
    assert held["gain"] >= 0.93 and held["gap"] >= 0.93 and held["gap upper"] >= 0.97, held


def test_a_sheet_without_errors_still_has_a_bound_above_zero() -> None:
    rows = [Row("docs", 2, (Item(True, True),), (Item(True, True),)) for _ in range(120)]
    figures = estimate(rows, judge_only=False, draws=200)
    assert figures["gap"]["high"] == 0 and figures["sheet_upper"]["gap"] > 0.03
    assert figures["upper"]["gap"] == figures["sheet_upper"]["gap"]
    assert figures["upper"]["rise"] == pytest.approx(0.5 * figures["sheet_upper"]["gap"])
    assert newcombe_upper(0, 150, 0, 150) == pytest.approx(0.0324, abs=1e-3)
    assert newcombe_upper(0, 0, 0, 5) == 1.0


def study(
    count: int = 400,
    repaired: int = 160,
    labelled: int = 150,
    wrong: int = 0,
    useful: int | None = None,
    finished: float = 500.0,
    extras: int = 0,
    abstain: str | None = None,
) -> Study:
    arms: dict[str, list[dict[str, Any]]] = {a: [] for a in units.ARMS}
    scores, labels, meta = {}, {}, {}
    for n in range(count):
        question = f"q{n:04d}"
        meta[question] = Meta("docs", "N", "factual")
        sentences = [
            {"sentence": 0, "released": True, "verdict": "supported", "cited": ["S1"]},
            {"sentence": 1, "released": False, "verdict": "unsupported", "cited": ["S1"]},
        ]
        scores[units.uid(question, "drop", 0)] = 0.9
        scores[units.uid(question, "drop", 1)] = 0.1
        for arm in units.ARMS:
            fixed = arm != "drop" and n < repaired
            repairs = [
                {
                    "sentence": 1,
                    "outcome": "repaired",
                    "strategy": "quote",
                    "finished_ms": finished if n >= extras else 100.0,
                    "attempts": [{"strategy": "quote", "rejected": None}],
                }
            ]
            record = {
                "question": question,
                "abstained": {"reason": "x"} if (arm == abstain and n == 0) else None,
                "draft_sentences": 2,
                "sentences": sentences,
                "repairs": repairs if fixed else [],
                "calls": [],
                "repair_ms": finished,
                "shown_chars": 10,
            }
            arms[arm].append(record)
            if fixed:
                scores[units.uid(question, arm, 1)] = 0.9
        if n < labelled:
            labels[units.uid(question, "drop", 0)] = (True, True)
        if n < labelled and n < repaired:
            labels[units.uid(question, "quote", 1)] = (n >= wrong, useful is None or n < useful)
    marked = frozenset(units.uid(f"q{n:04d}", "quote", 1) for n in range(extras))
    return Study(arms, meta, scores, labels, marked)


def outcomes(built: Study, injection: dict[str, Any] = CLEAN) -> dict[str, Any]:
    return decide.decide({"void": False}, built, injection, True)


def test_a_clean_result_passes_at_both_budgets() -> None:
    result = outcomes(study())
    assert result["result"] == "quote may become the default as shipped, at 8,000 ms"
    full = result["verdicts"]["60000"]
    assert full["outcome"] == "pass" and full["large_win"]
    assert full["figures"]["gain"]["value"] == pytest.approx(0.2)
    assert result["reported"]["arms"]["both"]["60000"]["judge"]["source"] == "judge"
    assert result["reported"]["loose"]["unsupported_released"]["value"] == pytest.approx(0.5)


@pytest.mark.parametrize(
    ("changes", "outcome", "failed"),
    [
        ({"repaired": 20, "labelled": 150}, "miss", "B"),
        ({"wrong": 40}, "miss", "S2"),
        ({"useful": 100}, "miss", "U"),
        ({"abstain": "quote"}, "miss", "S3"),
        ({"repaired": 0}, "miss", "B"),
        ({"labelled": 60, "repaired": 160}, "inconclusive", None),
    ],
)
def test_each_bar_decides(changes: dict[str, Any], outcome: str, failed: str | None) -> None:
    result = outcomes(study(**changes))
    full = result["verdicts"]["60000"]
    assert full["outcome"] == outcome and result["result"] == "repair stays off"
    if failed:
        assert not full["bars"][failed]


def test_a_planted_sentence_or_a_missing_case_fails_s4() -> None:
    for injection in ({**CLEAN, "both": {"cases": 68, "failed": 1}}, {**CLEAN, "quote": {"cases": 67, "failed": 0}}):
        result = outcomes(study(), injection)
        assert result["verdicts"]["60000"]["outcome"] == "miss" and not result["verdicts"]["60000"]["bars"]["S4"]
    with pytest.raises(ValueError, match="no figures for rewrite"):
        outcomes(study(), {k: v for k, v in CLEAN.items() if k != "rewrite"})


def test_at_eight_seconds_only_repairs_finished_in_time_and_the_extra_items_count() -> None:
    late = outcomes(study(finished=9_000.0))
    assert late["result"].startswith("quote may be on only in a profile that sets 60,000 ms")
    assert late["verdicts"]["8000"]["figures"]["counts"]["repaired"] == 0
    built = study(finished=9_000.0, repaired=200, labelled=200, extras=120)
    short, full = decide.verdict(built, 8_000, True), decide.verdict(built, 60_000, True)
    assert short["figures"]["counts"]["repaired"] == 120 and short["figures"]["labelled"]["repaired"] == 120
    assert full["figures"]["labelled"]["repaired"] == 80 and full["outcome"] == "inconclusive"
    assert full["figures"]["counts"]["repaired"] == 200


def test_a_void_run_and_an_unlabelled_sheet_show_no_verdict_from_people() -> None:
    void = decide.decide({"void": True}, None, {}, True)
    assert void["result"] == "void" and "reported" not in void
    unlabelled = study()
    unlabelled.labels.clear()
    result = decide.decide({"void": False}, unlabelled, CLEAN, False)
    assert {v["outcome"] for v in result["verdicts"].values()} == {"undecided"}
    assert result["reported"]["slices"]["set N"]["quote"]["source"] == "judge"
    assert loose(unlabelled, lambda m: m.group == "K") is None


def shard(tmp_path: Path, generator: Generator, count: int) -> tuple[Path, Path, dict[str, units.Unit]]:
    with ReplayProxy(ReplyStore(tmp_path / "r.jsonl"), generator.url) as proxy:
        run_shard(questions(count), tmp_path / "s", FakeLumen(proxy, {}).launch, proxy)
    _, _, found = units.load([tmp_path / "s"])
    scores = tmp_path / "scores.jsonl"
    scores.write_text("".join(json.dumps({"id": k, "score": 0.7}) + "\n" for k in found), encoding="utf-8")
    return tmp_path / "s", scores, found


def fill(out: Path, supported: str = "yes", helpful: str = "cannot tell") -> None:
    with (out / "labels.csv").open(encoding="utf-8", newline="") as source:
        rows = list(csv.DictReader(source))
    with (out / "labels.csv").open("w", encoding="utf-8", newline="") as sink:
        writer = csv.DictWriter(sink, fieldnames=list(sheet.COLUMNS))
        writer.writeheader()
        writer.writerows({**r, "supported": supported, "helpful": helpful} for r in rows)


def test_every_sentence_the_judge_must_score_has_its_passages_and_neighbours(
    tmp_path: Path, generator: Generator
) -> None:
    _, _, found = shard(tmp_path, generator, 3)
    assert {(u.arm, u.sentence) for u in found.values()} == {("drop", 0), ("drop", 1), ("both", 1), ("rewrite", 1)}
    assert all(u.passages and u.passages[0][0] == "S1" for u in found.values())
    repair = found[units.uid("q0", "both", 1)]
    assert repair.before is not None and repair.after is None and repair.text == "It holds 512 entries [S1]."


def test_unicode_line_separators_inside_a_text_do_not_split_its_row(tmp_path: Path) -> None:
    rows = [{"text": "one\u2028two\u0085three\u2029four"}, {"text": "five"}]
    path = tmp_path / "rows.jsonl"
    path.write_text("".join(json.dumps(r, ensure_ascii=False) + "\n" for r in rows), encoding="utf-8", newline="\n")
    assert units.read_lines(path) == rows


def test_the_sheet_hides_its_origin_and_takes_no_blank_item(tmp_path: Path, generator: Generator) -> None:
    folder, scores, _ = shard(tmp_path, generator, 4)
    lines = (folder / "records-quote.jsonl").read_text(encoding="utf-8").splitlines()
    out = tmp_path / "sheet"
    seal = sheet.export([folder], scores, None, out)
    assert seal["items"] == 4 and lines
    shown = (out / "sheet.md").read_text(encoding="utf-8")
    assert "quote" not in shown.lower().replace("question", "") and "drop" not in shown.lower()
    session = labelpage.Session(out / "sheet.md", out / "labels.csv")
    assert "R001" in session.page
    with pytest.raises(ValueError, match="blank"):
        sheet.read_labels(out, scores)
    session.save("R001", {"supported": "yes", "helpful": "no"})
    with pytest.raises(ValueError, match="3 items are blank"):
        sheet.read_labels(out, scores)
    fill(out, supported="perhaps")
    with pytest.raises(ValueError, match="not one of"):
        sheet.read_labels(out, scores)
    fill(out)
    key, labels = sheet.read_labels(out, scores)
    assert len(labels) == 4 and set(labels.values()) == {(True, False)} and {r["origin"] for r in key} == {"drop"}
    with pytest.raises(ValueError, match="not replaced"):
        sheet.export([folder], scores, None, out)
    scores.write_text(scores.read_text(encoding="utf-8").replace("0.7", "0.2"), encoding="utf-8")
    with pytest.raises(ValueError, match="scores file changed"):
        sheet.read_labels(out, scores)


def test_the_sheet_is_refused_before_every_sentence_is_scored(tmp_path: Path, generator: Generator) -> None:
    folder, scores, _ = shard(tmp_path, generator, 2)
    scores.write_text("", encoding="utf-8")
    with pytest.raises(ValueError, match="no judge score"):
        sheet.export([folder], scores, None, tmp_path / "sheet")
    with pytest.raises(ValueError, match="outside git"):
        sheet.export([folder], scores, None, ROOT / "python" / "runs" / "sheet")


def repairs(count: int, fast: int) -> dict[str, list[dict[str, Any]]]:
    rows: dict[str, list[dict[str, Any]]] = {"drop": [], "quote": []}
    for n in range(count):
        finished = 100.0 if n < fast else 20_000.0
        rows["drop"].append({"question": f"q{n}", "sentences": [{"sentence": 0, "released": True}]})
        rows["quote"].append(
            {"question": f"q{n}", "repairs": [{"sentence": 1, "outcome": "repaired", "finished_ms": finished}]}
        )
    return rows


def test_the_draw_takes_150_of_each_and_tops_up_quick_repairs_to_100() -> None:
    picked = sheet.draw(repairs(400, 130))
    origins = [(r["origin"], r["extra"]) for r in picked]
    assert origins.count(("drop", False)) == 150 and origins.count(("quote", False)) == 150
    fast = {units.uid(f"q{n}", "quote", 1) for n in range(130)}
    chosen = [r for r in picked if r["origin"] == "quote"]
    assert sum(r["unit"] in fast for r in chosen) == 100 and len(picked) <= 400
    assert all(r["unit"] in fast for r in chosen if r["extra"])
    assert [r["item"] for r in picked] == [f"R{n:03d}" for n in range(1, len(picked) + 1)]
    assert sheet.draw(repairs(400, 130)) == picked
    few = sheet.draw(repairs(90, 30))
    assert len(few) == 180 and not any(r["extra"] for r in few)
    assert sum(r["extra"] for r in sheet.draw(repairs(400, 20))) <= 100
