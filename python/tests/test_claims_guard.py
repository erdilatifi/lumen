import json
from pathlib import Path

from lumen_lab.claims_guard import (
    ADR_URL,
    Repo,
    audit_rows,
    check,
    ledger_evidence,
    page_numbers,
    rounds_to,
    unindexed_decisions,
)
from lumen_lab.paths import ROOT

FILES = frozenset({"benchmarks/results/run.md", "crates/x/tests/api.rs", "docs/page.md"})
HEADER = "| # | Claim | Location | Evidence | Checked | Verdict |\n| --- | --- | --- | --- | --- | --- |\n"


def repo(tmp_path: Path) -> Repo:
    for name, text in {
        "benchmarks/results/run.md": "recall 0.893 on 140 cases",
        "crates/x/tests/api.rs": "fn spans_match() {}\n",
        "docs/page.md": "one\ntwo\n",
    }.items():
        (tmp_path / name).parent.mkdir(parents=True, exist_ok=True)
        (tmp_path / name).write_text(text, encoding="utf-8")
    return Repo(tmp_path, FILES)


def ledger(source: str) -> str:
    return f'| <a id="claim-1"></a>1 | Recall 0.893 | {source} | measured | stands | none |\n'


def test_the_committed_claims_pass() -> None:
    assert check(ROOT) == []


def test_a_ledger_row_naming_a_committed_file_passes(tmp_path: Path) -> None:
    assert ledger_evidence(ledger("`benchmarks/results/run.md`"), repo(tmp_path)) == []


def test_a_bare_file_name_resolves_inside_the_repository(tmp_path: Path) -> None:
    assert ledger_evidence(ledger("`run.md`"), repo(tmp_path)) == []


def test_a_missing_ledger_file_fails(tmp_path: Path) -> None:
    found = ledger_evidence(ledger("`benchmarks/results/gone.md`"), repo(tmp_path))
    assert found == ["claim 1: evidence benchmarks/results/gone.md is not in the repository"]


def test_a_ledger_row_without_a_file_fails(tmp_path: Path) -> None:
    assert ledger_evidence(ledger("stage-1 runs"), repo(tmp_path)) == ["claim 1: names no committed evidence file"]


def test_an_uncommitted_file_is_allowed_when_marked(tmp_path: Path) -> None:
    assert ledger_evidence(ledger("`python/runs/x.json` (not committed)"), repo(tmp_path)) == []


def test_a_page_number_must_be_in_the_ledger_or_a_named_file(tmp_path: Path) -> None:
    assert page_numbers("- Recall 0.893 here.\n", ledger("x"), repo(tmp_path)) == []
    assert page_numbers("- 140 cases (`run.md`).\n", "", repo(tmp_path)) == []
    found = page_numbers("- Recall 0.91 here.\n", ledger("x"), repo(tmp_path))
    assert found == ["1: 0.91 is in no ledger row and no file the paragraph names"]


def test_rounding_is_allowed_only_to_fewer_decimals() -> None:
    assert rounds_to("0.075", "0.07532618")
    assert not rounds_to("0.08", "0.075")
    assert rounds_to("0.89", "0.893")
    assert not rounds_to("456", "455.0")


def test_an_audit_row_with_a_real_test_and_location_passes(tmp_path: Path) -> None:
    row = "| B1 | Spans match | `docs/page.md:2` | `crates/x/tests/api.rs::spans_match` | test ran | holds |\n"
    assert audit_rows(HEADER + row, repo(tmp_path)) == []


def test_an_audit_row_naming_a_missing_test_fails(tmp_path: Path) -> None:
    row = "| B1 | Spans match | `docs/page.md:2` | `crates/x/tests/api.rs::gone` | test ran | holds |\n"
    assert audit_rows(HEADER + row, repo(tmp_path)) == ["3: gone is not defined in crates/x/tests/api.rs"]


def test_an_audit_row_past_the_end_of_its_file_fails(tmp_path: Path) -> None:
    row = "| B1 | Spans match | `docs/page.md:9` | `run.md` | read | holds |\n"
    assert audit_rows(HEADER + row, repo(tmp_path)) == ["3: location docs/page.md:9 is past the end of the file"]


def test_an_audit_row_may_cite_a_marked_uncommitted_file(tmp_path: Path) -> None:
    row = "| B1 | Timing | `docs/page.md:1` | `python/runs/t.json` (not committed); `run.md` | read | holds |\n"
    assert audit_rows(HEADER + row, repo(tmp_path)) == []
    bare = row.replace(" (not committed)", "")
    assert audit_rows(HEADER + bare, repo(tmp_path)) == ["3: evidence python/runs/t.json is not in the repository"]


def test_an_unproven_claim_must_name_its_open_item(tmp_path: Path) -> None:
    row = "| B1 | On PyPI | `docs/page.md:1` | `run.md` | not published | unproven-blocked |\n"
    assert audit_rows(HEADER + row, repo(tmp_path)) == ["3: an unproven claim must name its open item"]
    named = row.replace("not published", "not published, O3")
    assert audit_rows(HEADER + named, repo(tmp_path)) == []


def test_an_unknown_verdict_fails(tmp_path: Path) -> None:
    row = "| B1 | Spans match | `docs/page.md:1` | `run.md` | read | probably |\n"
    assert audit_rows(HEADER + row, repo(tmp_path)) == [
        "3: verdict 'probably' is not one of holds, fixed, reworded, unproven-blocked"
    ]


def test_a_decision_record_missing_from_the_index_fails(tmp_path: Path) -> None:
    (tmp_path / "docs" / "adr").mkdir(parents=True)
    (tmp_path / "docs" / "book" / "src").mkdir(parents=True)
    (tmp_path / "docs" / "adr" / "0001-one.md").write_text("# 0001. One\n", encoding="utf-8")
    (tmp_path / "docs" / "adr" / "0002-two.md").write_text("# 0002: Two\n", encoding="utf-8")
    index = tmp_path / "docs" / "book" / "src" / "decisions.md"
    index.write_text(f"| 0001 | [One]({ADR_URL}0001-one.md) |\n", encoding="utf-8")
    missing = f"0002-two.md: the index has no row starting | 0002 | [Two]({ADR_URL}0002-two.md)"
    assert unindexed_decisions(tmp_path) == [missing]
    index.write_text(index.read_text(encoding="utf-8") + f"| 0002 | [Two]({ADR_URL}0002-two.md) (proposed) |\n")
    assert unindexed_decisions(tmp_path) == []


def bracket(path: Path) -> tuple[int, range, float]:
    data = json.loads(path.read_text(encoding="utf-8"))
    n, threshold = data["calibration_cases"], data["threshold"]
    below = max((p for p in data["curve"] if p["threshold"] <= threshold), key=lambda p: p["threshold"])
    above = min((p for p in data["curve"] if p["threshold"] > threshold), key=lambda p: p["threshold"])
    return n, range(round(above["coverage"] * n), round(below["coverage"] * n)), data["target_risk"]


def test_claim_13_lies_inside_the_committed_calibration_curves() -> None:
    results = ROOT / "benchmarks" / "results"
    for name, answered, wrong, coverage, risk in [
        ("rust-synth-a3-context-calibration.json", 39, 6, "27.9%", "4.3%"),
        ("rmcp-synth-a3-context-calibration.json", 22, 6, "14.6%", "4.0%"),
    ]:
        n, possible, target = bracket(results / name)
        assert answered in possible, (name, possible)
        assert (wrong + 1) / (n + 1) <= target
        assert (f"{answered / n:.1%}", f"{wrong / n:.1%}") == (coverage, risk)
