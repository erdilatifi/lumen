import argparse
import io
import json
from pathlib import Path

import pytest

from lumen_lab import cli


def claims_file(tmp_path: Path) -> Path:
    path = tmp_path / "claims.jsonl"
    rows = [{"id": f"c{i}", "claim": f"claim {i}", "premise": {"text": f"passage {i}"}} for i in range(3)]
    path.write_text("".join(json.dumps(r) + "\n" for r in rows), encoding="utf-8")
    return path


def run(monkeypatch: pytest.MonkeyPatch, claims: Path, out: Path, typed: str) -> list[dict[str, str]]:
    monkeypatch.setattr("sys.stdin", io.StringIO(typed))
    cli.cmd_label(argparse.Namespace(claims=str(claims), out=str(out)))
    return cli.read_jsonl(out) if out.exists() else []


def test_labels_resume_and_stop_at_end_of_input(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    claims, out = claims_file(tmp_path), tmp_path / "human.jsonl"
    first = run(monkeypatch, claims, out, "﻿s\nx\np\n")
    assert [(r["id"], r["label"]) for r in first] == [("c0", "supported"), ("c1", "partial")]
    second = run(monkeypatch, claims, out, "u\n")
    assert [r["label"] for r in second] == ["supported", "partial", "unsupported"]
    assert all(r["labeller"] == "human" for r in second)


def test_q_stops_without_writing(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    assert run(monkeypatch, claims_file(tmp_path), tmp_path / "human.jsonl", "q\n") == []
