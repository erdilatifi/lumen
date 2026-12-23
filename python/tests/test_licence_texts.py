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
        "repository": f"https://example.org/{name}",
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


def add_crate(repo: Path, monkeypatch: pytest.MonkeyPatch, name: str, **fields: str) -> None:
    metadata = third_party.cargo_metadata(repo, [TARGET])[0]
    metadata["packages"].append(crate(repo, name) | fields)
    metadata["resolve"]["nodes"][0]["deps"].append({"pkg": name, "dep_kinds": [{"kind": None}]})
    metadata["resolve"]["nodes"].append({"id": name, "deps": []})
    monkeypatch.setattr(third_party, "cargo_metadata", lambda root, targets: [metadata])


def store(repo: Path, key: str) -> None:
    folder = repo / "python/lumen_lab/licences"
    write(folder / "stored.txt", "Stored terms.\n")
    entry = {"source": "https://example.org/stored", "note": "Read from the repository.", "files": ["stored.txt"]}
    write(folder / "index.json", json.dumps({key: entry}))


def drop_text(repo: Path) -> None:
    (repo / "web/node_modules/.pnpm/second@2.0.0/node_modules/second/licence.md").unlink()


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


def test_the_desktop_window_adds_its_own_crates(repo: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    server = third_party.cargo_metadata(repo, [TARGET])[0]
    window = {
        "packages": [crate(repo, "lumen-desktop"), crate(repo, "toolkit")],
        "resolve": {
            "nodes": [
                {"id": "lumen-desktop", "deps": [{"pkg": "toolkit", "dep_kinds": [{"kind": None}]}]},
                {"id": "toolkit", "deps": []},
            ]
        },
    }
    window["packages"][0]["source"] = None
    monkeypatch.setattr(
        third_party, "cargo_metadata", lambda root, targets: [window if root.name == "desktop" else server]
    )
    write(repo / "registry/toolkit/LICENSE", "Window terms.\n")
    packager = third_party.Part("packer", "1.0.0", "MIT", "https://example.org/packer")
    monkeypatch.setattr(licence_texts, "PACKAGERS", {"linux": (packager,)})
    store(repo, "packer 1.0.0")

    status, text = run(repo, "--target", TARGET, "--desktop")
    assert status == 0
    assert "toolkit 1.0.0" in text and "shipped 1.0.0" in text
    assert "Stored terms." in text and "packer 1.0.0" in text


def test_a_desktop_text_is_not_stale_when_the_window_does_not_ship(repo: Path) -> None:
    folder = repo / "python/lumen_lab/licences"
    write(folder / "stored.txt", "Stored terms.\n")
    entry = {"source": "https://example.org/stored", "files": ["stored.txt"], "desktop": True}
    write(folder / "index.json", json.dumps({"window-only 1.0.0": entry}))
    assert licence_texts.add_stored({}, folder, True, False) == []
    assert licence_texts.add_stored({}, folder, True, True) == [
        "window-only 1.0.0 no longer ships, remove its stored text"
    ]


def test_a_part_without_a_text_fails(repo: Path, capsys: pytest.CaptureFixture[str]) -> None:
    drop_text(repo)
    assert run(repo, "--web") == (1, "")
    assert "no licence text for second 2.0.0 (ISC)" in capsys.readouterr().err


def test_a_crate_takes_the_text_of_its_own_repository(repo: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    add_crate(repo, monkeypatch, "sibling", repository="https://example.org/shipped")
    status, text = run(repo, "--target", TARGET)
    assert status == 0
    note = "This text is from the shipped 1.0.0 package, from the same repository: https://example.org/shipped"
    assert f"Used by: sibling 1.0.0 (MIT)\n{'=' * 78}\n\n{note}\n\nPermission" in text


@pytest.mark.parametrize(
    "fields",
    [{}, {"repository": "https://example.org/shipped", "license": "MPL-2.0"}],
)
def test_a_crate_of_another_repository_or_licence_takes_no_text(
    repo: Path, monkeypatch: pytest.MonkeyPatch, fields: dict[str, str]
) -> None:
    add_crate(repo, monkeypatch, "sibling", **fields)
    assert run(repo, "--target", TARGET) == (1, "")


def test_a_stored_text_is_written_with_its_source(repo: Path) -> None:
    drop_text(repo)
    store(repo, "second 2.0.0")
    status, text = run(repo, "--web")
    assert status == 0
    assert "Source: https://example.org/stored\nRead from the repository.\n\nStored terms.\n" in text


def test_a_stored_text_of_another_version_does_not_count(repo: Path) -> None:
    drop_text(repo)
    store(repo, "second 1.9.0")
    assert run(repo, "--web") == (1, "")


def test_a_stored_text_for_a_part_with_its_own_text_fails(repo: Path, capsys: pytest.CaptureFixture[str]) -> None:
    store(repo, "second 2.0.0")
    assert run(repo, "--web") == (1, "")
    assert "second 2.0.0 carries its own text" in capsys.readouterr().err


def test_a_stored_text_nothing_ships_fails_the_full_run(repo: Path, capsys: pytest.CaptureFixture[str]) -> None:
    store(repo, "gone 1.0.0")
    assert run(repo, "--web")[0] == 0
    every = [argument for target in third_party.TARGETS for argument in ("--target", target)]
    (repo / "out.txt").unlink()
    assert run(repo, *every, "--web") == (1, "")
    assert "gone 1.0.0 no longer ships" in capsys.readouterr().err


def test_every_stored_text_is_in_the_repository() -> None:
    folder = third_party.ROOT / licence_texts.STORED
    index = json.loads((folder / "index.json").read_text(encoding="utf-8"))
    named = {name for entry in index.values() for name in entry["files"]}
    assert named == {path.name for path in folder.iterdir()} - {"index.json"}
    assert all(entry["source"].startswith("https://") for entry in index.values())
    assert not any("<year>" in (folder / name).read_text(encoding="utf-8") for name in named)


def test_directml_is_neither_listed_nor_shipped(tmp_path: Path) -> None:
    write(
        tmp_path / "build/download/dist.tsv", "x86_64-pc-windows-msvc\tdirectml\thttps://x/ms@1.31.0/a+directml.tar\n"
    )
    crates = [{"name": "ort-sys", "manifest_path": str(tmp_path / "Cargo.toml")}]
    assert {part.name for part in third_party.native_parts(crates)} == {"ONNX Runtime"}
    release = (third_party.ROOT / ".github/workflows/release.yml").read_text(encoding="utf-8")
    assert "*.dll" not in release
