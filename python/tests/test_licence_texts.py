import json
from pathlib import Path
from typing import Any

import pytest

from lumen_lab import licence_texts, third_party

LOCK = """
importers:

  .:
    dependencies:
      first:
        version: 1.0.0
      second:
        version: 2.0.0

snapshots:

  first@1.0.0: {}

  second@2.0.0: {}
"""

TARGET = "x86_64-unknown-linux-gnu"
SHARED = "Permission is hereby granted.\n"


def write(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")


def crate(root: Path, name: str) -> dict[str, Any]:
    return {
        "id": name,
        "name": name,
        "version": "1.0.0",
        "license": "MIT",
        "license_file": None,
        "source": None if name == "lumen-cli" else "registry+https://github.com/rust-lang/crates.io-index",
        "targets": [{"kind": ["lib"]}],
        "manifest_path": str(root / "registry" / name / "Cargo.toml"),
    }


@pytest.fixture
def repo(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> Path:
    metadata = {
        "packages": [crate(tmp_path, "lumen-cli"), crate(tmp_path, "shipped")],
        "resolve": {
            "nodes": [
                {"id": "lumen-cli", "deps": [{"pkg": "shipped", "dep_kinds": [{"kind": None}]}]},
                {"id": "shipped", "deps": []},
            ]
        },
    }
    monkeypatch.setattr(third_party, "cargo_metadata", lambda root, targets: [metadata])
    write(tmp_path / "web/pnpm-lock.yaml", LOCK)
    write(tmp_path / "registry/shipped/LICENSE-MIT", SHARED)
    write(tmp_path / "registry/shipped/vendored/COPYING", "Vendored terms.\n")
    write(tmp_path / "registry/shipped/src/license.rs", "Source code.\n")
    for name, version in (("first", "1.0.0"), ("second", "2.0.0")):
        folder = tmp_path / f"web/node_modules/.pnpm/{name}@{version}/node_modules/{name}"
        write(folder / "package.json", json.dumps({"name": name, "version": version, "license": "ISC"}))
        write(folder / "licence.md", SHARED.replace("\n", "  \r\n"))
    write(tmp_path / "web/node_modules/.pnpm/first@1.0.0/node_modules/first/NOTICE", "Credit the authors.\n")
    return tmp_path


def run(repo: Path, *ships: str) -> tuple[int, str]:
    output = repo / "out.txt"
    status = licence_texts.main([str(output), *ships], repo)
    return status, output.read_text(encoding="utf-8") if output.exists() else ""


def test_every_text_is_written_once_under_all_its_parts(repo: Path) -> None:
    status, text = run(repo, "--target", TARGET, "--web")
    assert status == 0
    assert text.count("Permission is hereby granted.") == 1
    assert "Used by: first 1.0.0 (ISC), second 2.0.0 (ISC), shipped 1.0.0 (MIT)\n" in text
    assert "Vendored terms." in text
    assert "Credit the authors." in text
    assert "Source code." not in text


def test_each_form_holds_only_what_it_ships(repo: Path) -> None:
    assert "first 1.0.0" not in run(repo, "--target", TARGET)[1]
    assert "shipped 1.0.0" not in run(repo, "--web")[1]


def test_a_new_part_without_a_text_fails(repo: Path, capsys: pytest.CaptureFixture[str]) -> None:
    (repo / "web/node_modules/.pnpm/second@2.0.0/node_modules/second/licence.md").unlink()
    assert run(repo, "--web") == (1, "")
    assert "second 2.0.0 (ISC)" in capsys.readouterr().err


def test_a_known_part_without_a_text_is_named(repo: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    (repo / "web/node_modules/.pnpm/second@2.0.0/node_modules/second/licence.md").unlink()
    monkeypatch.setattr(licence_texts, "WITHOUT_TEXT", frozenset({"second"}))
    status, text = run(repo, "--web")
    assert status == 0
    assert "- second 2.0.0 (ISC): https://www.npmjs.com/package/second/v/2.0.0\n" in text


def test_directml_is_named_only_for_windows(tmp_path: Path) -> None:
    write(
        tmp_path / "build/download/dist.tsv", "x86_64-pc-windows-msvc\tdirectml\thttps://x/ms@1.31.0/a+directml.tar\n"
    )
    crates = [{"name": "ort-sys", "manifest_path": str(tmp_path / "Cargo.toml")}]
    assert {part.name for part in third_party.native_parts(crates, [TARGET])} == {"ONNX Runtime"}
    windows = third_party.native_parts(crates, ["x86_64-pc-windows-msvc"])
    assert {part.name for part in windows} == {"ONNX Runtime", "DirectML"}
