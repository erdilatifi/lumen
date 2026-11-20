import json
from pathlib import Path

import pytest

from lumen_lab.external import FORMAT_VERSION, ResultsFormatError, parse_results

ROOT = Path(__file__).resolve().parents[2]
SCHEMA = json.loads((ROOT / "docs" / "schema" / "score-external-v1.json").read_text(encoding="utf-8"))
EXAMPLES = sorted((ROOT / "examples" / "score-external").glob("results-*.jsonl"))


def lines(*rows: object) -> str:
    return "\n".join(json.dumps(r) for r in rows) + "\n"


def test_valid_results_are_accepted() -> None:
    text = lines(
        {"id": "q1", "passages": [{"text": "a"}]},
        {"question": "Who?", "version": "1.0", "passages": []},
        {"id": "q3", "version": "1.7", "extra": True, "passages": [{"document": "d.md", "text": "b", "note": 1}]},
        {"id": "q4", "passages": [{"document": "d.md", "start": 0, "end": 0}, {"document": "d", "start": 3, "end": 9}]},
    )
    parsed = parse_results("\n" + text + "   \n")
    assert [r.get("id") for r in parsed] == ["q1", None, "q3", "q4"]
    assert EXAMPLES
    for path in EXAMPLES:
        assert parse_results(path.read_text(encoding="utf-8"))


@pytest.mark.parametrize(
    ("row", "message"),
    [
        ("not json", "line 1: not valid JSON"),
        ([1, 2], "line 1: must be a JSON object"),
        ({"passages": []}, "line 1: needs a string id or question"),
        ({"id": 7, "question": "q", "passages": []}, "line 1.id: must be a string"),
        ({"id": "q"}, "line 1.passages: required"),
        ({"id": "q", "passages": "text"}, "line 1.passages: required"),
        ({"id": "q", "passages": ["text"]}, "line 1.passages[0]: a passage must be an object"),
        ({"id": "q", "passages": [{}]}, "line 1.passages[0]: needs text, or document with start and end"),
        ({"id": "q", "passages": [{"text": 3}]}, "line 1.passages[0].text: must be a string"),
        ({"id": "q", "passages": [{"document": "d", "start": 1}]}, "give both start and end"),
        ({"id": "q", "passages": [{"document": "d", "start": -1, "end": 2}]}, "non-negative integers"),
        ({"id": "q", "passages": [{"document": "d", "start": True, "end": 2}]}, "non-negative integers"),
        ({"id": "q", "passages": [{"document": "d", "start": 1.5, "end": 2}]}, "non-negative integers"),
        ({"id": "q", "passages": [{"document": "d", "start": 5, "end": 2}]}, "end must not be before start"),
        ({"id": "q", "passages": [{"start": 1, "end": 2}]}, "start and end need a document"),
    ],
)
def test_invalid_results_are_rejected_with_the_line_and_field(row: object, message: str) -> None:
    text = row if isinstance(row, str) else json.dumps(row)
    with pytest.raises(ResultsFormatError, match=message.replace("[", r"\[").replace("]", r"\]")):
        parse_results(text)
    with pytest.raises(ResultsFormatError, match=r"^line 2"):
        parse_results(lines({"id": "ok", "passages": []}) + text)


@pytest.mark.parametrize("version", ["2.0", "0.9", "1", "1.0.1", "v1.0", 1.0, None])
def test_version_field_is_enforced(version: object) -> None:
    with pytest.raises(ResultsFormatError, match=r"line 1\.version: .* this lumen-lab reads results format 1\.x"):
        parse_results(json.dumps({"id": "q", "version": version, "passages": []}))


def test_schema_file_matches_the_reader() -> None:
    version = SCHEMA["properties"]["version"]
    assert version["default"] == FORMAT_VERSION
    assert version["pattern"] == r"^1\.[0-9]+$"
    assert SCHEMA["required"] == ["passages"]
    assert SCHEMA["anyOf"] == [{"required": ["id"]}, {"required": ["question"]}]
    passage = SCHEMA["$defs"]["passage"]
    assert set(passage["properties"]) == {"text", "document", "start", "end"}
    assert passage["dependentRequired"] == {"start": ["end", "document"], "end": ["start", "document"]}
    assert SCHEMA["$defs"]["offset"] == {**SCHEMA["$defs"]["offset"], "type": "integer", "minimum": 0}
