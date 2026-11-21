from pathlib import Path

import pytest

from lumen_lab.labelpage import Session, render, split_sheet

SHEET = """# Audit

Rubric line with `code`.

## A001

**Question**

```text
What is ⟦cited⟧ here?
```

See [file](https://example.com/a.rs).

## A002

Second item.
"""


def write(tmp_path: Path, labels: str) -> tuple[Path, Path]:
    sheet = tmp_path / "sheet.md"
    sheet.write_text(SHEET, encoding="utf-8")
    path = tmp_path / "labels.csv"
    path.write_text(labels, encoding="utf-8")
    return sheet, path


def test_sheet_splits_into_preamble_and_items() -> None:
    preamble, items = split_sheet(SHEET)
    assert "Rubric" in preamble
    assert list(items) == ["A001", "A002"]
    assert "Second item." in items["A002"]


def test_render_escapes_and_marks_the_cited_text() -> None:
    out = render("```text\n<b> ⟦x⟧\n```\n[f](https://e.com/x)")
    assert "&lt;b&gt; <mark>x</mark>" in out
    assert '<a href="https://e.com/x"' in out


def test_save_writes_the_row_and_keeps_the_others(tmp_path: Path) -> None:
    sheet, labels = write(tmp_path, "item,correct,supported,note\nA001,,,\nA002,,,\n")
    Session(sheet, labels).save("A002", {"correct": "partial", "supported": "yes", "note": "a, b"})
    assert labels.read_text(encoding="utf-8") == ('item,correct,supported,note\nA001,,,\nA002,partial,yes,"a, b"\n')


def test_save_rejects_a_value_outside_the_rubric(tmp_path: Path) -> None:
    sheet, labels = write(tmp_path, "item,correct,supported,note\nA001,,,\n")
    with pytest.raises(ValueError):
        Session(sheet, labels).save("A001", {"correct": "maybe"})


@pytest.mark.parametrize(
    ("header", "column", "good", "bad"),
    [
        ("item,contains,ambiguous,note", "contains", "partly", "maybe"),
        ("item,contains,ambiguous,note", "ambiguous", "possibly", "maybe"),
        ("item,label,note", "label", "skip", "maybe"),
    ],
)
def test_every_audit_sheet_rubric_is_enforced(tmp_path: Path, header: str, column: str, good: str, bad: str) -> None:
    sheet, labels = write(tmp_path, f"{header}\nA001{',' * header.count(',')}\n")
    session = Session(sheet, labels)
    session.save("A001", {column: good})
    with pytest.raises(ValueError):
        session.save("A001", {column: bad})


def test_labels_for_items_missing_from_the_sheet_are_refused(tmp_path: Path) -> None:
    sheet, labels = write(tmp_path, "item,class,accept,quote,note\nR009,,,,\n")
    with pytest.raises(SystemExit):
        Session(sheet, labels)


def test_the_key_file_is_never_opened(tmp_path: Path) -> None:
    sheet, _ = write(tmp_path, "item,correct\n")
    with pytest.raises(SystemExit):
        Session(sheet, tmp_path / "key.json")
