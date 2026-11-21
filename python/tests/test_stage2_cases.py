import argparse
from typing import Any

import pytest

from lumen_lab import cli


def case(i: str, split: str, stale: bool = False) -> dict[str, Any]:
    return {"id": i, "split": split, "stale": stale}


CASES = [case("a", "test"), case("b", "dev"), case("c", "test"), case("d", "test", stale=True)]


def args(tier: str | None, splits: list[str]) -> argparse.Namespace:
    return argparse.Namespace(tier=tier, splits=splits, eval_set="e", name="n", generation=1)


def test_without_a_tier_only_the_split_label_filters() -> None:
    assert [c["id"] for c in cli.stage2_cases(args(None, ["test"]), CASES)] == ["a", "c"]


def test_a_tier_is_opened_on_every_scored_case_then_split_filtered(monkeypatch: pytest.MonkeyPatch) -> None:
    opened: list[tuple[str, list[str], str]] = []

    def fake(a: argparse.Namespace, name: str, tier: str, cases: list[dict[str, Any]], purpose: str) -> Any:
        opened.append((tier, [c["id"] for c in cases], purpose))
        return [c for c in cases if c["id"] in {"b", "c"}]

    monkeypatch.setattr(cli, "open_tier", fake)
    chosen = cli.stage2_cases(args("dev", ["dev", "test"]), CASES)
    assert [c["id"] for c in chosen] == ["b", "c"]
    assert opened == [("dev", ["a", "b", "c"], "stage2 n")]
