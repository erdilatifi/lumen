import json
from pathlib import Path
from typing import Any

import pytest

from lumen_lab import third_party

LOCK = """
importers:

  .:
    dependencies:
      '@scope/used':
        specifier: ^1.0.0
        version: 1.0.0(react@19.0.0)
    devDependencies:
      tester:
        specifier: ^2.0.0
        version: 2.0.0

snapshots:

  '@scope/used@1.0.0(react@19.0.0)':
    dependencies:
      inner: 3.0.0
    optionalDependencies:
      '@types/react': 19.0.0

  inner@3.0.0: {}

  tester@2.0.0: {}
"""

UV = """
[[package]]
name = "app"
version = "0.1.0"
source = { editable = "." }
dependencies = [{ name = "needed" }]

[package.dev-dependencies]
dev = [{ name = "tester" }]

[[package]]
name = "needed"
version = "1.0"
source = { registry = "https://pypi.org/simple" }

[[package]]
name = "tester"
version = "2.0"
source = { registry = "https://pypi.org/simple" }
"""

REGISTRY = """
    Spec {
        id: "small",
        repo: "org/small-onnx",
        revision: "abc",
    },
"""

MODELS = "| `small` | `org/small-onnx` | `abc` | same repo | Apache-2.0 | data |\n"


def crate(name: str, licence: str = "MIT", kind: str = "lib") -> dict[str, Any]:
    return {
        "id": name,
        "name": name,
        "version": "1.0.0",
        "license": licence,
        "license_file": None,
        "source": None if name == "lumen-cli" else "registry+https://github.com/rust-lang/crates.io-index",
        "targets": [{"kind": [kind]}],
        "manifest_path": f"{name}/Cargo.toml",
    }


def edge(name: str, kind: str | None = None) -> dict[str, Any]:
    return {"pkg": name, "dep_kinds": [{"kind": kind}]}


METADATA = {
    "packages": [
        crate("lumen-cli"),
        crate("shipped"),
        crate("derive", kind="proc-macro"),
        crate("tested"),
        crate("built"),
    ],
    "resolve": {
        "nodes": [
            {
                "id": "lumen-cli",
                "deps": [edge("shipped"), edge("derive"), edge("tested", "dev"), edge("built", "build")],
            },
            {"id": "shipped", "deps": []},
        ]
    },
}


@pytest.fixture
def repo(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> Path:
    files = {
        "python/uv.lock": UV,
        "sdk/python/uv.lock": UV,
        "web/pnpm-lock.yaml": LOCK,
        "web/node_modules/.pnpm/inner@3.0.0/node_modules/inner/package.json": json.dumps(
            {"name": "inner", "version": "3.0.0", "license": "ISC"}
        ),
        "crates/lumen-models/src/registry.rs": REGISTRY,
        "docs/book/src/models.md": MODELS,
    }
    for name, text in files.items():
        path = tmp_path / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
    monkeypatch.setattr(third_party, "cargo_metadata", lambda root: [METADATA])
    return tmp_path


def test_only_what_ships_is_listed(repo: Path) -> None:
    assert third_party.main([], repo) == 0
    page = (repo / third_party.PAGE).read_text(encoding="utf-8")
    for row in (
        "| shipped | 1.0.0 | MIT |",
        "| @scope/used | 1.0.0 | unknown |",
        "| inner | 3.0.0 | ISC |",
        "| needed | 1.0 | unknown |",
        "| small | org/small-onnx | Apache-2.0 | https://huggingface.co/org/small-onnx/tree/abc |",
    ):
        assert row in page
    for name in ("derive", "tested", "built", "tester", "@types/react", "lumen-cli |"):
        assert f"| {name}" not in page


def test_check_fails_when_the_list_is_out_of_date(repo: Path) -> None:
    third_party.main([], repo)
    assert third_party.main(["--check"], repo) == 0
    lock = repo / "web/pnpm-lock.yaml"
    lock.write_text(LOCK.replace("inner: 3.0.0", "inner: 3.0.1").replace("inner@3.0.0", "inner@3.0.1"), "utf-8")
    assert third_party.main(["--check"], repo) == 1


def test_a_licence_that_cannot_be_read_here_keeps_the_committed_one(repo: Path) -> None:
    third_party.main([], repo)
    (repo / "web/node_modules/.pnpm/inner@3.0.0/node_modules/inner/package.json").unlink()
    assert third_party.main(["--check"], repo) == 0


def test_the_desktop_window_has_its_own_table(repo: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    window = {
        "packages": [crate("lumen-desktop") | {"source": None}, crate("shipped"), crate("toolkit")],
        "resolve": {
            "nodes": [
                {"id": "lumen-desktop", "deps": [edge("shipped"), edge("toolkit")]},
                {"id": "shipped", "deps": []},
                {"id": "toolkit", "deps": []},
            ]
        },
    }
    (repo / "desktop").mkdir()
    monkeypatch.setattr(
        third_party,
        "cargo_metadata",
        lambda root, targets=(): [window] if root.name == "desktop" else [METADATA],
    )
    assert third_party.main([], repo) == 0
    page = (repo / third_party.PAGE).read_text(encoding="utf-8")
    section = page.split(f"## {third_party.WINDOW}")[1].split("\n## ")[0]
    assert "| toolkit | 1.0.0 | MIT |" in section
    assert "shipped" not in section
    assert "lumen-desktop |" not in page
