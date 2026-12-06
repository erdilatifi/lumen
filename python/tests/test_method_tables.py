import json
import shutil
from pathlib import Path

import pytest

from lumen_lab import method_tables
from lumen_lab.paths import ROOT

PAPER = ROOT / "docs" / "method" / "paper.md"
SOURCES = [
    "benchmarks/results/exact-context.json",
    "benchmarks/reference/t9.json",
    "benchmarks/results/m25-citation-audit.json",
    "benchmarks/bakeoff-v2/report.json",
]


@pytest.fixture
def root(tmp_path: Path) -> Path:
    for relative in SOURCES:
        target = tmp_path / relative
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy(ROOT / relative, target)
    return tmp_path


def edit(root: Path, relative: str, change: dict[str, object]) -> None:
    path = root / relative
    data = json.loads(path.read_text(encoding="utf-8"))
    node = data
    *parents, leaf = change["path"]  # type: ignore[misc]
    for key in parents:
        node = node[key]
    node[leaf] = change["value"]
    path.write_text(json.dumps(data), encoding="utf-8")


def test_the_committed_paper_matches_the_committed_data() -> None:
    assert method_tables.check(PAPER.read_text(encoding="utf-8"), ROOT) == []


def test_every_table_has_a_block_in_the_paper() -> None:
    assert set(method_tables.blocks(PAPER.read_text(encoding="utf-8"))) == set(method_tables.TABLES)


def test_an_edited_paper_table_is_found() -> None:
    paper = PAPER.read_text(encoding="utf-8").replace("| 13 of 70 |", "| 12 of 70 |")
    assert method_tables.check(paper, ROOT) == ["table exact-context: differs from the committed data"]


def test_a_missing_and_an_unknown_block_are_found() -> None:
    paper = PAPER.read_text(encoding="utf-8").replace("<!-- table:backends -->", "<!-- table:other -->")
    assert method_tables.check(paper, ROOT) == ["table backends: no marked block", "table other: unknown block"]


def test_a_stored_t9_bound_that_disagrees_with_its_counts_stops(root: Path) -> None:
    edit(root, "benchmarks/reference/t9.json", {"path": ["errors"], "value": 0})
    with pytest.raises(method_tables.Mismatch, match="T9 primary bound"):
        method_tables.certification(root)


def test_a_stored_t10_bound_that_disagrees_with_its_counts_stops(root: Path) -> None:
    edit(root, "benchmarks/results/exact-context.json", {"path": ["constructed", "t10", "u"], "value": 0.2})
    with pytest.raises(method_tables.Mismatch, match="constructed T10 bound"):
        method_tables.exact_context(root)


def test_a_stored_false_fire_share_that_disagrees_with_its_counts_stops(root: Path) -> None:
    edit(root, "benchmarks/bakeoff-v2/report.json", {"path": ["fires", 0, "false_fires"], "value": 6})
    with pytest.raises(method_tables.Mismatch, match="false-fire share"):
        method_tables.backends(root)


def test_t9_reads_only_committed_counts(root: Path) -> None:
    assert "| certified | 5.0% | 5.0% | 50 of 360 | 1 | 0.0914 | no |" in method_tables.certification(root)


def test_the_audit_bounds_are_wilson_as_in_the_source_report(root: Path) -> None:
    assert "| all | 2,511 / 2,511 | 100.0% | [99.8%, 100.0%] |" in method_tables.citation_audit(root)
