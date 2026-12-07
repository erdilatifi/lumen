import argparse
import subprocess
from pathlib import Path

import pytest

from lumen_lab import cli, reference


def git(root: Path, *args: str) -> None:
    subprocess.run(
        ["git", "-c", "user.name=t", "-c", "user.email=t@t", *args], cwd=root, check=True, capture_output=True
    )


def test_a_read_is_refused_until_the_last_one_is_committed(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    log = tmp_path / "set.reads.jsonl"
    git(tmp_path, "init", "-q")
    log.write_text("{}\n", encoding="utf-8")
    assert cli.uncommitted(log)
    git(tmp_path, "add", log.name)
    git(tmp_path, "commit", "-qm", "read")
    assert not cli.uncommitted(log)
    log.write_text("{}\n{}\n", encoding="utf-8")
    monkeypatch.setattr(reference, "log_path", lambda *a: log)
    monkeypatch.setattr(cli, "reference_records", lambda: pytest.fail("the data was read"))
    with pytest.raises(SystemExit, match="commit it before the next read"):
        cli.cmd_reference_export(argparse.Namespace(prereg=None, out="x", split="fit"))
