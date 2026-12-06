import json
from pathlib import Path
from typing import Any

import pytest

from lumen_lab.stats import binomial_cdf, clopper_pearson, clopper_pearson_upper

FIXTURE = Path(__file__).resolve().parents[2] / "crates" / "lumen-stats" / "tests" / "fixtures" / "binomial.json"
TOLERANCE = 1e-9


def rows() -> list[dict[str, Any]]:
    data = json.loads(FIXTURE.read_text(encoding="utf-8"))
    return [r for r in data["rows"] if 1 <= r["n"] <= 1_000]


@pytest.mark.parametrize("row", rows(), ids=lambda r: f"k{r['k']}-n{r['n']}-d{r['delta']}")
def test_clopper_pearson_matches_the_crate_reference(row: dict[str, Any]) -> None:
    k, n, delta = row["k"], row["n"], row["delta"]
    assert clopper_pearson_upper(k, n, delta) == pytest.approx(row["upper"], abs=TOLERANCE)
    lower, upper = clopper_pearson(k, n, 2 * delta)
    assert lower == pytest.approx(row["lower"], abs=TOLERANCE)
    assert upper == pytest.approx(row["upper"], abs=TOLERANCE)
    assert binomial_cdf(k, n, row["p"]) == pytest.approx(row["cdf"], abs=TOLERANCE)


def test_fixture_covers_the_planned_sizes() -> None:
    assert {r["n"] for r in rows()} == {1, 5, 30, 59, 60, 100, 459, 1_000}
