import copy
import json
import sys
from pathlib import Path
from typing import Any

import pytest

from lumen_lab import spangold
from lumen_lab.cli import main
from lumen_lab.paths import ROOT

FIXTURE = Path(__file__).parent / "fixtures" / "span-gold"
GOLD = FIXTURE / "gold.jsonl"


def items() -> list[dict[str, Any]]:
    return [json.loads(line) for line in GOLD.read_text(encoding="utf-8").splitlines()]


def run(monkeypatch: pytest.MonkeyPatch, *argv: str) -> int | str | None:
    monkeypatch.setattr(sys, "argv", ["lumen-lab", "span-gold", "check", *argv])
    with pytest.raises(SystemExit) as stop:
        main()
    return stop.value.code


def write(path: Path, rows: list[Any]) -> Path:
    path.write_text("".join(json.dumps(r) + "\n" for r in rows), encoding="utf-8", newline="\n")
    return path


def test_constructed_gold_passes_with_and_without_root(monkeypatch: pytest.MonkeyPatch) -> None:
    assert run(monkeypatch, str(GOLD)) == 0
    assert run(monkeypatch, str(GOLD), "--root", str(ROOT)) == 0


def test_the_schema_example_is_one_of_the_fixture_items() -> None:
    example = json.loads((ROOT / "schemas" / "examples" / "span-gold-0.1.json").read_text(encoding="utf-8"))
    assert example == items()[0]
    assert spangold.problems([(1, example)], ROOT) == []


@pytest.mark.parametrize(
    ("change", "message"),
    [
        (lambda i: i.pop("label_type"), "'label_type' is a required property"),
        (lambda i: i.update(label_type="guessed"), "label_type: 'guessed' is not one of"),
        (lambda i: i.update(answerable=False), "spans: [{"),
        (lambda i: i.update(spans=[]), "spans: [] should be non-empty"),
        (lambda i: i["spans"][0]["selector"].pop(), "selector: [{"),
        (lambda i: i["spans"][0].update(page=3), "Additional properties are not allowed ('page'"),
    ],
)
def test_schema_problems_name_the_field(change: Any, message: str) -> None:
    item = copy.deepcopy(items()[0])
    change(item)
    found = spangold.problems([(4, item)], None)
    assert found and all(p.line == 4 and p.item == "handbook-1" for p in found)
    assert any(message in p.message for p in found), found


def test_a_position_that_disagrees_with_exact_is_caught_without_root() -> None:
    item = items()[0]
    item["spans"][0]["selector"][1]["end"] += 1
    [problem] = spangold.problems([(1, item)], None)
    assert "spans 57 code points, exact has 56" in problem.message


def test_root_catches_an_offset_that_no_longer_holds(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    source = tmp_path / "python" / "tests" / "fixtures" / "span-gold" / "handbook.md"
    source.parent.mkdir(parents=True)
    original = (FIXTURE / "handbook.md").read_text(encoding="utf-8")
    source.write_text("Draft. " + original, encoding="utf-8", newline="\n")
    assert run(monkeypatch, str(GOLD)) == 0
    assert run(monkeypatch, str(GOLD), "--root", str(tmp_path)) == 1
    found = spangold.problems(spangold.read_items(GOLD), tmp_path)
    assert {p.item for p in found} == {"handbook-1", "handbook-2"}
    assert all("exact is not at" in p.message for p in found)


def test_a_missing_source_is_a_problem(tmp_path: Path) -> None:
    [problem] = spangold.problems([(1, items()[0])], tmp_path)
    assert problem.message.endswith("file not found")


def test_bad_json_and_unreadable_files_exit_2(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    bad = tmp_path / "bad.jsonl"
    bad.write_text('{"format": \n', encoding="utf-8")
    assert run(monkeypatch, str(bad)) == 2
    assert run(monkeypatch, str(tmp_path / "absent.jsonl")) == 2


def test_failing_items_exit_1_and_are_reported_by_line(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    rows = items()
    rows[2]["question"] = ""
    path = write(tmp_path / "gold.jsonl", rows)
    assert run(monkeypatch, str(path)) == 1
    out = capsys.readouterr().out
    assert f"{path}:3 handbook-3: question:" in out
    assert out.rstrip().endswith("3 items, 1 with problems")
