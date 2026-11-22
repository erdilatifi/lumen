import json
from pathlib import Path

from lumen_lab import verify_input


def claim(i: int) -> dict[str, object]:
    return {"id": f"c{i}", "claim": f"Claim {i} holds.", "label": "supported", "premise": {"text": f"Premise {i}."}}


def test_single_has_one_claim_and_its_premise() -> None:
    rows = verify_input.single([claim(0)])
    passage = {"id": "p0", "text": "Premise 0."}
    assert rows == [{"format": "lumen-verify/0.1", "id": "c0", "answer": "Claim 0 holds.", "passages": [passage]}]
    assert "question" not in rows[0]


def test_grouped_keeps_file_order_and_a_short_tail() -> None:
    rows = verify_input.grouped([claim(i) for i in range(7)])
    assert [r["id"] for r in rows] == ["c0+c1+c2+c3+c4", "c5+c6"]
    assert rows[0]["answer"] == " ".join(f"Claim {i} holds." for i in range(5))
    assert [p["text"] for p in rows[1]["passages"]] == ["Premise 5.", "Premise 6."]


def test_write_produces_both_files(tmp_path: Path) -> None:
    counts = verify_input.write([claim(i) for i in range(10)], tmp_path)
    assert counts == (10, 2)
    lines = (tmp_path / "five.jsonl").read_text(encoding="utf-8").splitlines()
    assert len(lines) == 2
    assert json.loads(lines[0])["format"] == "lumen-verify/0.1"
