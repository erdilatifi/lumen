import importlib.util
import json
import random
import sys
from pathlib import Path
from typing import Any

import numpy as np
import pytest
import yaml

from lumen_lab.display import evaluate as ev
from lumen_lab.display import measures, methods, promotion, run, sets

ROOT = Path(__file__).resolve().parents[2]


def sentence(text: str, index: int, label: Any = 1) -> dict[str, Any]:
    return {"text": text, "index": index, "attributable": label}


def question(
    *sentences: dict[str, Any], quotes: list[tuple[int, str]] | None = None, name: str = "q"
) -> dict[str, Any]:
    chosen = quotes if quotes is not None else [(1, "one"), (2, "two"), (3, "three")]
    return {
        "query": name,
        "quotes": [{"idx": i, "text": t} for i, t in chosen],
        "answers": [{"answer": "", "attributable": 0, "sentences": list(sentences)}],
    }


def jsonl(path: Path, rows: list[dict[str, Any]]) -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("".join(json.dumps(r) + "\n" for r in rows), encoding="utf-8")
    return path


def read_hagrid(tmp_path: Path, *questions: dict[str, Any]) -> list[sets.Row]:
    return list(sets.hagrid([jsonl(tmp_path / "train.jsonl", list(questions))]))


@pytest.mark.parametrize(
    ("text", "claim", "evidence"),
    [
        ("Water boils [1].", "Water boils.", "one"),
        ("Water [2] boils [2].", "Water boils.", "two"),
        ("Water boils [2, 2].", "Water boils.", "two"),
        ("Water boils [3-3].", "Water boils.", "three"),
        ("Water boils [ 1 and 1 ] [sic].", "Water boils [sic].", "one"),
    ],
)
def test_a_sentence_that_cites_one_quote_is_kept(tmp_path: Path, text: str, claim: str, evidence: str) -> None:
    assert read_hagrid(tmp_path, question(sentence(text, 0))) == [sets.Claim(claim, evidence, 1, "q")]


@pytest.mark.parametrize(
    ("text", "reason"),
    [
        ("Water boils [in 1990] [9].", "unclear brackets"),
        ("Water boils [1.5].", "unclear brackets"),
        ("Water boils [9] [1].", "cites a number that is not one quote"),
        ("Water boils [2-4].", "cites a number that is not one quote"),
        ("Water boils.", "cites no quote"),
        ("Water boils [citation needed].", "cites no quote"),
        ("Water boils [1][2].", "cites several quotes"),
        ("Water boils [1, 2 and 3].", "cites several quotes"),
        ("Water boils [1; 3].", "cites several quotes"),
        ("Water boils [1\N{EN DASH}2].", "cites several quotes"),
    ],
)
def test_a_sentence_is_dropped_under_the_first_case_that_applies(tmp_path: Path, text: str, reason: str) -> None:
    rows = read_hagrid(tmp_path, question(sentence("No mark.", 0), sentence(text, 1)))
    assert rows[1] == sets.Drop(reason)


def test_a_quote_number_used_twice_is_not_one_quote(tmp_path: Path) -> None:
    rows = read_hagrid(tmp_path, question(sentence("A [1].", 0), quotes=[(1, "x"), (1, "y")]))
    assert rows == [sets.Drop("cites a number that is not one quote")]


def test_the_sentence_before_is_found_by_index_and_inside_one_answer(tmp_path: Path) -> None:
    rows = read_hagrid(
        tmp_path,
        question(sentence("C [1].", 2), sentence("B.", 1), sentence("A [1].", 0)),
        question(sentence("D [2].", 0), sentence("E [2].", 1), name="r"),
    )
    assert rows == [
        sets.Claim("A.", "one", 1, "q"),
        sets.Drop("cites no quote"),
        sets.Drop("follows a sentence without a citation"),
        sets.Claim("D.", "two", 1, "r"),
        sets.Claim("E.", "two", 1, "r"),
    ]


def test_the_hagrid_label_is_the_one_of_the_sentence(tmp_path: Path) -> None:
    unlabelled = {"text": "D [1].", "index": 3}
    rows = read_hagrid(
        tmp_path,
        question(sentence("A [1].", 0, 1), sentence("B [1].", 1, 0), sentence("C [1].", 2, None), unlabelled),
        question(sentence("[1]", 0), sentence("E [1].", 1, 2), quotes=[(1, "x")]),
        question(sentence("F [1].", 0), quotes=[(1, " ")]),
    )
    assert [r.label if isinstance(r, sets.Claim) else r.reason for r in rows] == [
        1,
        0,
        "no label",
        "no label",
        "empty claim",
        "another label",
        "empty evidence",
    ]


def test_faithdial_reads_the_begin_list_exactly(tmp_path: Path) -> None:
    def turn(begin: Any, original: str | None = "original", response: str = "response") -> dict[str, Any]:
        return {"BEGIN": begin, "original_response": original, "response": response, "knowledge": "k"}

    turns = [
        turn(["Entailment"]),
        turn(["Hallucination"], original=""),
        turn(["Entailment", "Hallucination"], original=None),
        turn(["Entailment", "Uncooperative"]),
        turn(["Generic"]),
        turn(["hallucination"]),
        turn([]),
        turn(["Entailment"], original="", response=" "),
    ]
    path = tmp_path / "valid.json"
    path.write_text(json.dumps([{"dialog_idx": 7, "utterances": turns}]), encoding="utf-8")
    assert list(sets.faithdial([path])) == [
        sets.Claim("original", "k", 1, "7"),
        sets.Claim("response", "k", 0, "7"),
        sets.Claim("response", "k", 0, "7"),
        sets.Drop("another label"),
        sets.Drop("another label"),
        sets.Drop("another label"),
        sets.Drop("no label"),
        sets.Drop("empty claim"),
    ]


def test_vitaminc_reads_three_labels_and_needs_a_page(tmp_path: Path) -> None:
    def row(label: Any, page: Any = "P", evidence: str = "e") -> dict[str, Any]:
        return {"claim": "c", "evidence": evidence, "label": label, "page": page}

    rows = [
        row("SUPPORTS"),
        row("REFUTES"),
        row("NOT ENOUGH INFO"),
        row("supports"),
        row(None),
        row("SUPPORTS", page=""),
        row("REFUTES", page=None),
        row("SUPPORTS", evidence=""),
    ]
    assert list(sets.vitaminc([jsonl(tmp_path / "dev.jsonl", rows)])) == [
        sets.Claim("c", "e", 1, "P"),
        sets.Claim("c", "e", 0, "P"),
        sets.Claim("c", "e", 0, "P"),
        sets.Drop("another label"),
        sets.Drop("no label"),
        sets.Drop("empty page"),
        sets.Drop("empty page"),
        sets.Drop("empty evidence"),
    ]


def test_the_sources_are_pinned_and_never_a_test_file() -> None:
    assert set(sets.SOURCES) == {"hagrid", "faithdial", "vitaminc"}
    prereg = (ROOT / run.PREREG).read_text(encoding="utf-8")
    for source in sets.SOURCES.values():
        assert f"`{source.repo}` at `{source.revision}`" in prereg
        for file in source.files:
            assert f"`{file}`" in prereg
            assert "test" not in file


def claims(sizes: dict[str, int]) -> list[sets.Claim]:
    return [sets.Claim(f"{g}{i}", "e", i % 2, g) for g, size in sizes.items() for i in range(size)]


def test_the_cut_takes_whole_groups_until_the_next_would_pass_3000() -> None:
    sizes = {f"g{i:03}": 7 + i % 60 for i in range(200)}
    order = sorted(sizes)
    random.Random(20261222).shuffle(order)
    expected: list[str] = []
    while sum(sizes[g] for g in expected) + sizes[order[len(expected)]] <= 3000:
        expected.append(order[len(expected)])
    rows = claims(sizes)
    kept = sets.cut(rows)
    assert list(dict.fromkeys(c.group for c in kept)) == expected
    assert len(kept) == sum(sizes[g] for g in expected) <= 3000
    random.Random(1).shuffle(rows)
    assert {c.text for c in sets.cut(rows)} == {c.text for c in kept}
    assert len(sets.cut(claims({"a": 1500, "b": 1500}))) == 3000


def test_the_counts_name_every_drop_and_every_shortfall() -> None:
    kept, counts = sets.select([*claims({"a": 4}), sets.Drop("x"), sets.Drop("y"), sets.Drop("x")])
    assert (len(kept), counts["read"], counts["kept"], counts["dropped"]) == (4, 7, 4, {"x": 2, "y": 1})
    assert len(counts["shortfall"]) == 4
    groups = [str(i % 50) for i in range(400)]
    assert sets.shortfall([1] * 50 + [0] * 350, groups) == []
    assert sets.shortfall([1] * 49 + [0] * 351, groups) == ["49 supported claims, needs 50"]
    assert sets.shortfall([0] * 49 + [1] * 351, groups) == ["49 claims that are not supported, needs 50"]
    assert sets.shortfall([0, 1] * 200, ["a"] * 351 + groups[1:50]) == []
    assert sets.shortfall([0, 1] * 200, ["a"] * 352 + groups[1:49]) == ["49 groups, needs 50"]


def test_prepare_writes_the_counts_without_any_text(tmp_path: Path) -> None:
    rows = [{"claim": "secret claim", "evidence": "secret evidence", "label": "SUPPORTS", "page": "secret page"}]
    counts = sets.prepare("vitaminc", [jsonl(tmp_path / "dev.jsonl", rows)], tmp_path / "out")
    assert counts["read"] == counts["after_cut"] == 1
    assert "secret" not in (tmp_path / "out" / "vitaminc.counts.json").read_text(encoding="utf-8")
    row = json.loads((tmp_path / "out" / "vitaminc.input.jsonl").read_text(encoding="utf-8"))
    assert row["claim"] == "secret claim"
    assert "secret" not in row["claim_sha256"] + row["group_sha256"]
    with pytest.raises(ValueError, match=r"dev\.jsonl only"):
        sets.prepare("vitaminc", [jsonl(tmp_path / "test.jsonl", rows)], tmp_path / "out")


def sample(n: int, seed: int = 0, places: int = 2) -> tuple[Any, Any]:
    rng = np.random.default_rng(seed)
    scores = np.round(rng.random(n), places)
    return scores, (rng.random(n) < 0.2 + 0.5 * scores).astype(float)


def pool_adjacent(points: list[tuple[float, float]]) -> list[tuple[float, float, float]]:
    blocks: list[list[float]] = []
    for x in sorted({p[0] for p in points}):
        labels = [y for s, y in points if s == x]
        blocks.append([sum(labels), len(labels), x, x])
        while len(blocks) > 1 and blocks[-2][0] / blocks[-2][1] >= blocks[-1][0] / blocks[-1][1]:
            last = blocks.pop()
            blocks[-1] = [blocks[-1][0] + last[0], blocks[-1][1] + last[1], blocks[-1][2], last[3]]
    return [(total / size, low, high) for total, size, low, high in blocks]


@pytest.mark.parametrize("seed", range(5))
def test_isotonic_and_venn_abers_equal_pooling_by_hand(seed: int) -> None:
    x, y = sample(40, seed, places=1)
    points = list(zip(x.tolist(), y.tolist(), strict=True))

    def fitted(extra: list[tuple[float, float]], at: float) -> float:
        return next(v for v, low, high in pool_adjacent(points + extra) if low <= at <= high)

    grid = np.unique(x)
    assert methods.isotonic(x, y)(grid) == pytest.approx([fitted([], g) for g in grid])
    middle = (grid[0] + grid[1]) / 2
    assert methods.isotonic(x, y)(np.array([middle]))[0] == pytest.approx(
        (fitted([], grid[0]) + fitted([], grid[1])) / 2
    )
    queries = np.array([0.0, 0.05, 0.3, 0.33, 0.7, 0.95, 1.0])
    expected = []
    for q in queries:
        p0, p1 = fitted([(q, 0.0)], q), fitted([(q, 1.0)], q)
        expected.append(p1 / (1 - p0 + p1))
    assert methods.venn_abers(x, y)(queries) == pytest.approx(expected)


def test_the_logistic_fits_are_at_the_optimum_of_their_priors() -> None:
    x, y = sample(60, 3)
    for inputs, mean in ((methods.platt_inputs(x), [1.0, 0.0]), (methods.beta_inputs(x), [1.0, 1.0, 0.0])):
        w = methods.logistic(inputs, y, np.array(mean), np.ones(len(mean)))
        gradient = inputs.T @ (methods.sigmoid(inputs @ w) - y) + (w - mean)
        assert np.abs(gradient).max() < 1e-6


def test_the_constant_is_the_smoothed_share() -> None:
    assert methods.constant(np.zeros(8), np.array([1.0] * 3 + [0.0] * 5))(np.zeros(2)).tolist() == [0.4, 0.4]


def test_the_measures_on_values_worked_out_by_hand() -> None:
    p, y = np.array([0.0, 1.0, 0.5, 0.5]), np.array([0.0, 1.0, 1.0, 0.0])
    assert measures.brier(p, y) == 0.125
    assert measures.log_loss(p, y) == pytest.approx((-2 * np.log(0.999) - 2 * np.log(0.5)) / 4)
    assert measures.calibration_error(p, y) == 0.25
    assert measures.risk_coverage(p, y)[[2, 4, 9]] == pytest.approx([0.25, 0.25, 0.5])
    assert measures.reliability(p, y)[[0, 5, 9]].tolist() == [[1, 0, 0], [2, 1, 1], [1, 1, 1]]
    assert measures.slope_intercept(np.full(4, 0.5), y) is None


def test_the_debiased_error_is_near_zero_when_the_scores_are_right() -> None:
    rng = np.random.default_rng(5)
    p = rng.random(200_000)
    right = (rng.random(len(p)) < p).astype(float)
    assert measures.debiased_error(p, right) < 0.005
    shifted = (rng.random(len(p)) < 0.8 * p).astype(float)
    assert measures.debiased_error(p, shifted) == pytest.approx(0.2 / 3**0.5, abs=0.005)
    slope, intercept = measures.slope_intercept(p, right) or (0.0, 1.0)
    assert (slope, intercept) == pytest.approx((1, 0), abs=0.03)


def test_the_risk_coverage_curve_keeps_when_the_order_keeps() -> None:
    x, y = sample(300)
    assert measures.risk_coverage(methods.platt(x, y)(x), y) == pytest.approx(measures.risk_coverage(x, y))


def scored(groups: int = 120, size: int = 4, seed: int = 0) -> ev.Scored:
    rng = np.random.default_rng(seed)
    n = groups * size
    scores = np.round(rng.beta(0.6, 0.6, n), 4)
    labels = rng.random(n) < 0.35 + 0.3 * scores
    return ev.Scored("s", scores, labels, scores >= 0.55, np.arange(n) // size, 0.55)


def test_overruled_claims_are_removed_and_counted() -> None:
    data = ev.Scored("s", [0.9, 0.9, 0.2, 0.2, 0.55], [1, 1, 0, 0, 1], [1, 0, 0, 1, 1], list("abcde"), 0.55)
    assert data.overruled == 2
    assert data.scores.tolist() == [0.9, 0.2, 0.55]
    assert data.names.tolist() == ["a", "c", "e"]


def test_a_draw_keeps_groups_apart_and_leaves_the_rest_of_the_cut_group_out() -> None:
    data = scored(groups=40, size=6)
    rng = np.random.default_rng(1)
    for _ in range(50):
        draw = ev.Drawer(data).draw(rng, 50)
        assert draw is not None
        assert len(draw.train) == 50
        assert not set(data.group[draw.train]) & set(data.group[draw.evaluated])
        assert len(draw.evaluated) == 240 - 54


def test_a_group_drawn_twice_stays_on_one_side_with_both_copies() -> None:
    data = scored(groups=40, size=6)
    copies = np.bincount(np.random.default_rng(2).integers(0, 40, 40), minlength=40)
    drawer = ev.Drawer(data, copies)
    rng = np.random.default_rng(3)
    for _ in range(50):
        draw = drawer.draw(rng, 50)
        assert draw is not None
        evaluated = np.bincount(data.group[draw.evaluated], minlength=40)
        used = set(data.group[draw.train])
        assert all(evaluated[g] == (0 if g in used else 6 * copies[g]) for g in range(40))


def test_a_draw_with_too_few_evaluation_claims_is_dropped() -> None:
    rng = np.random.default_rng(1)
    assert ev.Drawer(scored(groups=69, size=1)).draw(rng, 50) is None
    assert ev.Drawer(scored(groups=70, size=1)).draw(rng, 50) is not None
    assert ev.Drawer(scored(groups=10, size=1)).draw(rng, 50) is None
    assert ev.one_size(scored(groups=60, size=1), 50) == {"draws": 0, "reported": False}


def test_one_size_repeats_and_reports_every_method(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(ev, "GROUP_RESAMPLES", 20)
    data = scored(groups=160)
    first = ev.one_size(data, 50)
    assert first == ev.one_size(data, 50)
    assert first["draws"] == 200
    assert set(first["methods"]) == {"raw", "platt", "beta", "isotonic", "venn_abers", "constant"}
    assert first["methods"]["raw"]["gain"] == 0
    assert first["methods"]["platt"]["gain"] > 0.02
    assert first["methods"]["constant"]["slope"] is None
    low, high = first["methods"]["platt"]["debiased_error_first_draw"]["interval"]
    assert low <= high
    assert 0 < first["promotion"]["shown"] <= 1


def result_at_50(raw: float, platt: float, rival: float = 0.2) -> dict[str, Any]:
    brier = {"raw": raw, "platt": platt, "beta": rival, "isotonic": rival, "venn_abers": rival}
    return {"sizes": {"50": {"reported": True, "methods": {m: {"brier": b} for m, b in brier.items()}}}}


def test_the_bars_of_set_a() -> None:
    results = {str(i): result_at_50(0.27, 0.15 + i / 1000) for i in range(11)}
    good = ev.judge_seen(results)
    assert good["passes"]
    assert good["mean_gain"] == pytest.approx(0.115)
    assert good["resamples"] == 10_000
    assert good["rivals"]["beta"]["interval"][0] > 0
    one_bad = ev.judge_seen(results | {"3": result_at_50(0.15, 0.171)})
    assert (one_bad["mean_gain_passes"], one_bad["no_large_loss_passes"], one_bad["passes"]) == (True, False, False)
    assert ev.judge_seen(results | {"3": result_at_50(0.15, 0.169)})["passes"]
    weak = ev.judge_seen({str(i): result_at_50(0.2, 0.2 + (-1) ** i / 100) for i in range(11)})
    assert (weak["mean_gain_passes"], weak["no_large_loss_passes"]) == (False, True)
    few = ev.judge_seen(results | {"3": {"sizes": {"50": {"reported": False}}}})
    assert few == {"passes": False, "too_few_draws": ["3"]}
    with pytest.raises(ValueError, match="11"):
        ev.judge_seen({"a": result_at_50(0.2, 0.1)})


def test_the_unseen_part_needs_two_counting_sets() -> None:
    data = {"a": scored(), "b": scored(seed=1)}
    results = {"a": result_at_50(0.27, 0.2), "b": result_at_50(0.27, 0.22)}
    one = ev.judge_unseen({"a": data["a"]}, results)
    assert one == {"judged": False, "passes": False, "counting": ["a"]}
    both = ev.judge_unseen(data, results, lambda d: ev.group_resamples(d, 30))
    assert both["judged"]
    assert both["passes"]
    assert both["mean_gain"] == pytest.approx(0.06)
    assert both["resamples"] == 30
    harmed = ev.judge_unseen(data, results | {"b": result_at_50(0.2, 0.23)}, lambda d: ev.group_resamples(d, 30))
    assert (harmed["mean_gain_passes"], harmed["passes"]) == (True, False)


def test_better_than_a_rival_needs_both_sets() -> None:
    def side(low: float, high: float) -> dict[str, Any]:
        return {"rivals": {r: {"interval": [low, high]} for r in methods.RIVALS}}

    assert set(ev.rival_verdicts(side(0.1, 0.2), side(0.1, 0.2)).values()) == {"Platt is better"}
    assert set(ev.rival_verdicts(side(0.1, 0.2), side(-0.1, 0.2)).values()) == {"no difference shown"}
    assert set(ev.rival_verdicts(side(0.1, 0.2), side(-0.2, -0.1)).values()) == {"no difference shown"}
    assert set(ev.rival_verdicts(side(-0.2, -0.1), side(-0.2, -0.1)).values()) == {"the rival is better"}


def test_the_promotion_rule_follows_the_product() -> None:
    rng = np.random.default_rng(4)
    x = np.tile([0.05, 0.95], 50)
    y = (rng.random(100) < 0.5).astype(float)
    each = np.array([f"a{i}" for i in range(100)])
    assert promotion.shown(x, y, each)
    assert not promotion.shown(x[:49], y[:49], each[:49])
    assert not promotion.shown(x, np.ones(100), each)
    assert not promotion.shown(x, (x < 0.5).astype(float), each)
    assert not promotion.shown(x, y, np.array([f"a{i % 4}" for i in range(100)]))
    fold, answer = promotion.folds(np.array([f"a{i % 20}" for i in range(100)]))
    assert np.bincount(fold).tolist() == [20] * 5
    assert all(len(set(fold[answer == a])) == 1 for a in range(20))


def test_the_fit_and_the_gain_equal_the_values_of_the_rust_crate() -> None:
    i = np.arange(60)
    x, y = (i * 37 % 101) / 100, (i * 7 % 5 < 2).astype(float)
    answers = np.array([f"a{k // 3}" for k in i])
    assert methods.platt_fit(x, y) == pytest.approx([0.022978455555778737, -0.3787022228850704], rel=1e-7)
    gain = promotion.cross_validated_gain(x, y, answers)
    assert gain == pytest.approx((0.06814606959654906, 0.04105812258486574), rel=1e-7)
    assert not promotion.shown(x, y, answers)


def test_the_raw_score_that_is_right_is_seldom_replaced() -> None:
    shares = ev.false_promotion([np.linspace(0.01, 0.99, 99)], simulations=60)
    assert set(shares) == {"1", "3", "5"}
    assert all(0 <= share < 0.25 for share in shares.values())


def write_set(folder: Path, name: str, data: ev.Scored, failed: int = 0, shortfall: list[str] | None = None) -> None:
    rows = [
        {"group_sha256": data.names[g], "label": int(y), "pred": int(s >= data.cut), "score": float(s)}
        for s, y, g in zip(data.scores, data.labels, data.group, strict=True)
    ]
    jsonl(folder / f"{name}.scores.jsonl", rows)
    counts = {"read": 900, "dropped": {"no label": 3}, "kept": 897, "after_cut": len(rows) + failed}
    run.write(folder / f"{name}.counts.json", counts | {"shortfall": shortfall or []})
    run.write(folder / f"{name}.run.json", {"failed": failed, "cut": data.cut})


def test_the_unseen_command_from_files_to_summary(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(ev, "GROUP_RESAMPLES", 10)
    monkeypatch.setattr(ev.group_resamples, "__defaults__", (10,))
    for name, value in (("DRAWS", 12), ("LEAST_DRAWS", 10), ("SIZES", (50,))):
        monkeypatch.setattr(ev, name, value)
    seen = {
        "format": run.SEEN_FORMAT,
        "judgement": ev.judge_seen({str(i): result_at_50(0.27, 0.15) for i in range(11)}),
    }
    write_set(tmp_path, "hagrid", scored(), shortfall=["49 groups, needs 50"])
    write_set(tmp_path, "faithdial", scored(seed=1), failed=9)
    write_set(tmp_path, "vitaminc", scored(seed=2), failed=10)
    alone = run.unseen(seen, tmp_path)
    assert alone["judgement"] == {"judged": False, "passes": False, "counting": ["faithdial"]}
    assert alone["sets"]["vitaminc"]["does_not_count"] == ["10 of 490 claims failed to score, over 2%"]
    assert "The feature stays off" in run.summary(alone)
    write_set(tmp_path, "vitaminc", scored(seed=2), failed=2)
    both = run.unseen(seen, tmp_path)
    assert both["judgement"]["judged"]
    assert set(both["judgement"]["gains"]) == {"faithdial", "vitaminc"}
    text = run.summary(both)
    assert "hagrid: does not count: 49 groups, needs 50" in text
    assert "B1" in text and "B2" in text
    write_set(tmp_path, "vitaminc", scored(seed=2))
    (tmp_path / "vitaminc.scores.jsonl").write_text("", encoding="utf-8")
    with pytest.raises(ValueError, match="0 scored"):
        run.unseen(seen, tmp_path)
    seen["judgement"]["passes"] = False
    with pytest.raises(ValueError, match="only after A1 and A2 pass"):
        run.unseen(seen, tmp_path)


def load_score() -> Any:
    spec = importlib.util.spec_from_file_location("display_score", ROOT / "benchmarks" / "display" / "score.py")
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    before = list(sys.path)
    spec.loader.exec_module(module)
    sys.path[:] = before
    return module


class Verdict:
    def __init__(self, score: float) -> None:
        self.pred = int(score >= 0.86)
        self.score = score


class Flaky:
    def __init__(self) -> None:
        self.calls: dict[str, int] = {}

    def check(self, doc: str, claim: str) -> Verdict:
        self.calls[claim] = self.calls.get(claim, 0) + 1
        if claim == "never" or (claim == "second" and self.calls[claim] == 1):
            raise TimeoutError("secret text")
        return Verdict(0.9)


def test_a_failed_claim_is_retried_once_then_dropped_and_counted(tmp_path: Path) -> None:
    score = load_score()
    rows = [
        {"claim_sha256": c, "group_sha256": "g", "label": 1, "claim": c, "evidence": "secret"}
        for c in ("first", "second", "never")
    ]
    source = jsonl(tmp_path / "hagrid.input.jsonl", rows)
    checker = Flaky()
    meta = {"verifier": {"uncertain_margin": 0.36}}
    found = score.score_set(checker, meta, source, tmp_path / "out")
    assert checker.calls == {"first": 1, "second": 2, "never": 2}
    assert (found["scored"], found["retried"], found["failed"]) == (2, 1, 1)
    assert found["errors"] == {"TimeoutError": 3}
    assert found["cut"] == 0.86
    written = [p.read_text(encoding="utf-8") for p in (tmp_path / "out").iterdir()]
    assert not any("secret" in text for text in written)
    with pytest.raises(FileExistsError):
        score.score_set(checker, meta, source, tmp_path / "out")


def test_the_workflow_scores_the_unseen_sets_only_on_request_and_after_set_a() -> None:
    text = (ROOT / ".github/workflows/display-eval.yml").read_text(encoding="utf-8")
    workflow = yaml.load(text, Loader=yaml.BaseLoader)
    assert set(workflow["on"]) == {"workflow_dispatch"}
    assert workflow["on"]["workflow_dispatch"]["inputs"]["unseen"]["default"] == "false"
    unseen = workflow["jobs"]["unseen"]
    assert unseen["needs"] == "seen"
    assert unseen["if"] == "${{ inputs.unseen }}"
    uploads = [s["with"]["path"] for s in unseen["steps"] if s.get("uses", "").startswith("actions/upload-artifact@")]
    assert not any("input" in path or "files" in path for path in uploads)
    assert "display prepare" not in json.dumps(workflow["jobs"]["seen"])
