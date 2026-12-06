from pathlib import Path

from lumen_lab.paths import ROOT
from lumen_lab.readme_claims import blocks, broken_links, check, check_files, numbers

LEDGER = "\n".join(
    [
        "| # | Claim | Source | Label type | Status | Known problems |",
        "|---|---|---|---|---|---|",
        '| <a id="claim-1"></a>1 | Support F1 is 0.893 on 1,200 sentences | x | human-labelled | measured | none |',
        '| <a id="claim-2"></a>2 | Throughput is 2.0 sentences/s | x | measured | met | none |',
    ]
)
ROW_1 = "[claim 1](docs/claims-ledger.md#claim-1)"


def findings(readme: str) -> list[str]:
    return check(readme, LEDGER, ROOT)


def test_the_committed_readme_passes() -> None:
    assert check_files(ROOT / "README.md", ROOT / "docs" / "claims-ledger.md") == []


def test_a_linked_number_with_its_label_type_passes() -> None:
    assert findings(f"F1 is 0.893 on 1,200 sentences (human-labelled; {ROW_1}).\n") == []


def test_an_unlinked_number_fails() -> None:
    assert findings("F1 is 0.893 (human-labelled).\n") == ["1: no ledger row or test link"]


def test_a_number_absent_from_the_linked_row_fails() -> None:
    assert findings(f"F1 is 0.93 (human-labelled; {ROW_1}).\n") == ["1: 0.93 is not in claim 1"]


def test_a_missing_label_type_fails() -> None:
    result = findings(f"F1 is 0.893 ({ROW_1}).\n")
    assert result == ["1: names none of the label types ['human-labelled']"]


def test_a_missing_row_fails() -> None:
    result = findings("F1 is 0.893 (human-labelled; [claim 9](docs/claims-ledger.md#claim-9)).\n")
    assert "1: claim 9 is not a ledger row" in result


def test_a_missing_file_fails() -> None:
    result = findings("See [the guide](docs/nowhere.md).\n")
    assert result == ["1: link target docs/nowhere.md does not exist"]


def test_a_claim_section_row_needs_a_link_without_numbers() -> None:
    readme = "## Limits\n\n- Answers can still be wrong.\n"
    assert findings(readme) == ["3: no ledger row or test link"]


def test_a_test_link_backs_a_number() -> None:
    assert findings("Recall is 3 of 4 ([test](python/tests/test_readme_claims.py)).\n") == []


def test_exempt_requirements_code_and_licence_years_pass() -> None:
    readme = "Requirements: Rust 1.92+, Node 20+.\n\nRun `lumen serve --port 7700` at <http://127.0.0.1:7700>.\n"
    readme += "\n## Licence\n\nSQuAD 2.0 (2018).\n"
    assert findings(readme) == []


def test_identifiers_and_ledger_link_text_carry_no_numbers() -> None:
    assert numbers(f"M42 and v1.5 and {ROW_1}") == []


def test_table_headers_and_rules_are_not_blocks() -> None:
    table = "| Check | F1 |\n|---|---|\n| Support | 0.893 |\n"
    assert [b.kind for b in blocks(table)] == ["row"]


def test_relative_links_in_the_path_pages_resolve() -> None:
    pages = sorted((ROOT / "docs" / "book" / "src" / "paths").glob("*.md"))
    assert pages
    for page in pages:
        assert broken_links(page.read_text(encoding="utf-8"), page.parent, ROOT) == [], page


def test_a_relative_ledger_link_from_a_subfolder_counts() -> None:
    row = "[claim 1](../claims-ledger.md#claim-1)"
    assert check(f"F1 is 0.893 (human-labelled; {row}).\n", LEDGER, ROOT / "docs" / "launch") == []


def test_another_file_with_a_claim_anchor_does_not_count() -> None:
    row = "[claim 1](docs/other-ledger.md#claim-1)"
    assert findings(f"F1 is 0.893 (human-labelled; {row}).\n") == [
        "1: link target docs/other-ledger.md#claim-1 does not exist",
        "1: no ledger row or test link",
    ]


def test_the_launch_drafts_pass() -> None:
    drafts = sorted((ROOT / "docs" / "launch").glob("*.md"))
    assert drafts
    for draft in drafts:
        assert check_files(draft, ROOT / "docs" / "claims-ledger.md") == [], draft


def test_check_files_names_the_readme(tmp_path: Path) -> None:
    readme = tmp_path / "README.md"
    ledger = tmp_path / "ledger.md"
    readme.write_text("F1 is 0.893.\n", encoding="utf-8")
    ledger.write_text(LEDGER, encoding="utf-8")
    assert check_files(readme, ledger) == [f"{readme}:1: no ledger row or test link"]
