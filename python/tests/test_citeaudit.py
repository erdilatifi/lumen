import json
import sys
from pathlib import Path

import pytest

from lumen_lab import citeaudit
from lumen_lab.anchor import capture
from lumen_lab.citeaudit import Citation, InputError
from lumen_lab.cli import main

DOC = "Alpha opens the file.\n\nBeta says lifetimes bound references.\n\nGamma ends it.\n"
QUOTE = "lifetimes bound references"


def cite(doc: str, quote: str, source: str = "doc.md", ident: str = "c1") -> Citation:
    start = doc.index(quote)
    anchor = capture(doc, start, start + len(quote))
    return Citation(ident, source, quote, anchor.prefix, anchor.suffix, start, start + len(quote))


def run(citation: Citation, doc: str | None) -> citeaudit.Finding:
    return citeaudit.audit_one(citation, doc)


def test_quote_at_its_offsets_is_intact() -> None:
    finding = run(cite(DOC, QUOTE), DOC)
    assert (finding.verdict, finding.context_changed) == ("intact", False)


def test_intact_quote_with_new_surroundings_flags_context() -> None:
    c = cite(DOC, QUOTE)
    edited = DOC[: c.start - 5] + "XXXXX" + DOC[c.start :]
    assert len(edited) == len(DOC)
    finding = run(c, edited)
    assert (finding.verdict, finding.context_changed) == ("intact", True)


def test_shifted_quote_is_moved_with_new_offsets() -> None:
    c = cite(DOC, QUOTE)
    edited = "A new first line.\n" + DOC
    finding = run(c, edited)
    assert finding.verdict == "moved"
    assert (finding.new_start, finding.new_end) == (c.start + 18, c.end + 18)
    assert edited[finding.new_start : finding.new_end] == QUOTE
    assert not finding.repeated
    assert not finding.context_changed


def test_repeated_quote_is_moved_to_the_copy_with_matching_context() -> None:
    c = cite(DOC, QUOTE)
    edited = f"Intro: {QUOTE}.\n\n" + DOC
    finding = run(c, edited)
    assert finding.verdict == "moved"
    assert finding.repeated
    assert finding.new_start == edited.index("Beta says ") + len("Beta says ")


def test_reworded_quote_between_known_context_is_changed_and_proposed() -> None:
    c = cite(DOC, QUOTE)
    edited = DOC.replace(QUOTE, "lifetimes constrain references")
    finding = run(c, edited)
    assert finding.verdict == "changed"
    assert finding.proposed == "lifetimes constrain references"


def test_quote_and_context_gone_is_lost() -> None:
    assert run(cite(DOC, QUOTE), "Something else entirely, with no trace of the old text.").verdict == "lost"


def test_absent_file_is_missing() -> None:
    assert run(cite(DOC, QUOTE), None).verdict == "missing"


def test_files_are_normalised_before_offsets_apply(tmp_path: Path) -> None:
    raw = "Zero​width\r\nline two holds " + QUOTE + "\r\n"
    (tmp_path / "doc.md").write_bytes(raw.encode("utf-8"))
    normal = "Zerowidth\nline two holds " + QUOTE + "\n"
    findings = citeaudit.audit([cite(normal, QUOTE)], citeaudit.file_reader(tmp_path))
    assert findings[0].verdict == "intact"


def test_records_round_trip_through_w3c_json() -> None:
    c = cite(DOC, QUOTE)
    assert citeaudit.read_citations([json.dumps(citeaudit.record(c)), ""]) == [c]


@pytest.mark.parametrize(
    "record",
    [
        {"target": {"source": "a"}},
        {"target": {"source": "a", "selector": {"type": "TextQuoteSelector", "exact": "x"}}},
        {
            "target": {
                "source": "a",
                "selector": [
                    {"type": "TextQuoteSelector", "exact": ""},
                    {"type": "TextPositionSelector", "start": 0, "end": 0},
                ],
            }
        },
        {
            "target": {
                "source": "a",
                "selector": [
                    {"type": "TextQuoteSelector", "exact": "x"},
                    {"type": "TextPositionSelector", "start": 3, "end": 1},
                ],
            }
        },
        {"target": "a"},
    ],
)
def test_malformed_records_are_input_errors(record: dict[str, object]) -> None:
    with pytest.raises(InputError):
        citeaudit.read_citations([json.dumps(record)])


def test_markdown_lists_only_citations_that_need_attention() -> None:
    good = run(cite(DOC, QUOTE), DOC)
    bad = run(cite(DOC, QUOTE, ident="c2"), None)
    text = citeaudit.markdown_report([good, bad])
    assert "1 intact" in text and "1 missing" in text
    assert "| c2 |" in text and "| c1 |" not in text
    assert "Every citation is intact." in citeaudit.markdown_report([good])


def audit_cli(tmp_path: Path, monkeypatch: pytest.MonkeyPatch, doc: str | None) -> int:
    if doc is not None:
        (tmp_path / "doc.md").write_text(doc, encoding="utf-8", newline="")
    citations = tmp_path / "citations.jsonl"
    citations.write_text(json.dumps(citeaudit.record(cite(DOC, QUOTE))) + "\n", encoding="utf-8")
    argv = ["lumen-lab", "audit-citations", str(citations), "--root", str(tmp_path)]
    argv += ["--json", str(tmp_path / "out.json"), "--md", str(tmp_path / "out.md")]
    monkeypatch.setattr(sys, "argv", argv)
    with pytest.raises(SystemExit) as stop:
        main()
    assert isinstance(stop.value.code, int)
    return stop.value.code


def test_cli_exits_zero_when_every_citation_is_intact(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    assert audit_cli(tmp_path, monkeypatch, DOC) == 0
    report = json.loads((tmp_path / "out.json").read_text(encoding="utf-8"))
    assert report["summary"]["verdicts"]["intact"] == 1


def test_cli_exits_one_when_a_citation_rotted(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    assert audit_cli(tmp_path, monkeypatch, None) == 1
    assert "missing" in (tmp_path / "out.md").read_text(encoding="utf-8")


def test_cli_exits_two_on_bad_input(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    bad = tmp_path / "bad.jsonl"
    bad.write_text("not json\n", encoding="utf-8")
    monkeypatch.setattr(sys, "argv", ["lumen-lab", "audit-citations", str(bad)])
    with pytest.raises(SystemExit) as stop:
        main()
    assert stop.value.code == 2


def span(
    ident: str, stratum: str, start: int, end: int, truth: dict[str, object] | None, **extra: str
) -> dict[str, object]:
    return {
        "id": ident,
        "pair": "src/a..b",
        "source": "src",
        "path": extra.get("path", "f.md"),
        "new_path": extra.get("new_path", "f.md"),
        "kind": "sentence",
        "start": start,
        "end": end,
        "text": extra["text"],
        "stratum": stratum,
        "truth": truth,
    }


def test_validation_scores_constructed_strata_and_counts_the_rest() -> None:
    old = DOC
    new = "Preface.\n" + DOC.replace("Gamma ends it.", "Gamma closes it.")
    s = old.index(QUOTE)
    alpha = old.index("Alpha opens")
    spans = [
        span("moved", "T1", s, s + len(QUOTE), {"class": "moved", "span": [s + 9, s + 9 + len(QUOTE)]}, text=QUOTE),
        span("gone", "T4", 0, 5, None, text="Alpha", path="g.md", new_path=""),
        span("t3", "T3", old.index("Gamma ends"), old.index("Gamma ends") + 14, None, text="Gamma ends it."),
        span("wrong", "T1", alpha, alpha + 5, {"class": "exact", "span": [alpha, alpha + 5]}, text="Alpha"),
    ]
    spans[1]["new_path"] = None
    pairs = {"src/a..b:f.md": {"id": "src/a..b:f.md", "old": old, "new": new}}
    citations, files, expected = citeaudit.validation_set(spans, pairs)
    assert set(files) == {"p00/f.md"}
    findings = citeaudit.audit(citations, lambda source: files.get(source))
    lines, data = citeaudit.validation_report(findings, expected)
    assert data["agreement"]["T1 moved"] == [1, 1]
    assert data["agreement"]["T4"] == [1, 1]
    assert data["agreement"]["T1 intact"] == [0, 1]
    assert data["failures"] == ["wrong"]
    assert data["verdicts_per_stratum"]["T3"] == {"changed": 1}
    assert data["rot_per_source"]["src"] == [4, 4]
    assert any("`wrong`: expected intact" in line for line in lines)
