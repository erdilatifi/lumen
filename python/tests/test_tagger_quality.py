from pathlib import Path
from typing import Any

import pytest

from lumen_lab.pii import tagger_quality as quality
from lumen_lab.pii.score import Found

DESIGN = Path(__file__).parents[2] / "docs" / "plans" / "2026-12-22-stage-3-design.md"


def same(index: int) -> int:
    return index


@pytest.mark.skipif(not DESIGN.exists(), reason="the design is kept outside the repository")
def test_the_design_holds_the_pinned_prototype() -> None:
    engine = quality.Prototype(DESIGN)
    text = "Please ask Tobias Lindqvist about the invoice."
    start = text.index("Tobias")
    tags: list[Found] = [(start, start + 6, 0.9, "first_name")]
    covered = {i for a, b, _, _ in engine.spans(text, engine.rules(text), tags) for i in range(a, b)}
    assert set(range(start, start + len("Tobias Lindqvist"))) <= covered
    assert not engine.spans(text, engine.rules(text), [(start, start + 6, 0.79, "first_name")])


def test_a_changed_prototype_is_refused(tmp_path: Path) -> None:
    changed = tmp_path / "design.md"
    blocks = [f"### `{name}.py`\n\n```python\nSTOP = set()\n```\n" for name in quality.PROTOTYPE]
    changed.write_text("\n".join(blocks), encoding="utf-8")
    with pytest.raises(ValueError, match="pinned prototype"):
        quality.prototype(changed)


def test_place_labels_need_a_near_anchor() -> None:
    anchor: Found = (0, 10, 0.9, "street_address")
    near: Found = (34, 40, 0.9, "city")
    far: Found = (35, 40, 0.9, "city")
    other: Found = (12, 20, 0.99, "phone_number")
    assert [s[:2] for s in quality.select([anchor, near, other], same, 0.8)] == [(0, 10), (34, 40)]
    assert [s[:2] for s in quality.select([anchor, far], same, 0.8)] == [(0, 10)]
    assert quality.select([near], same, 0.8) == []


def test_a_control_that_moves_is_named() -> None:
    known = dict(quality.CONTROLS[quality.RULES])
    assert quality.misses(quality.RULES, known) == []
    assert len(quality.misses(quality.RULES, known | {"primary": 0.9251})) == 1


@pytest.mark.parametrize(
    ("primary", "g", "tab", "passes"),
    [(0.96, 0.80, 0.80, True), (0.9599, 0.99, 0.99, False), (0.99, 0.7999, 0.9, False), (0.99, 0.9, 0.7999, False)],
)
def test_the_gate_uses_unrounded_figures(primary: float, g: float, tab: float, passes: bool) -> None:
    def half(precision: float) -> dict[str, Any]:
        return {
            "precision": precision,
            "trap_fp_per_1000": 0.0,
            "normal_floor": {},
            "types": {"name": {"recall": 0.9}, "address": {"recall": 0.9}},
        }

    report = {
        "primary": primary,
        "halves": {"g": primary, "tab": primary},
        "g": half(g),
        "tab": half(tab),
        "foreign": {"caught_recall": 0.9},
    }
    systems = {quality.BEST_RIVAL: report, "lumen-main": report}
    assert quality.decide(report, systems)["passes"] is passes
