import argparse
import re
import sys
from pathlib import Path
from typing import Any

from lumen_lab import third_party
from lumen_lab.third_party import ROOT, TARGETS, Part

PREFIXES = ("license", "licence", "copying", "notice", "copyright", "unlicense")
TEXT_FOLDERS = ("licenses", "licences")
CODE = {".rs", ".py", ".js", ".mjs", ".cjs", ".ts", ".json", ".toml", ".yml", ".yaml", ".c", ".h", ".go", ".map"}
WITHOUT_TEXT = frozenset(
    {
        "@react-three/fiber",
        "adobe-cmap-parser",
        "DirectML",
        "htmlescape",
        "ONNX Runtime",
        "ownedbytes",
        "pdf-extract",
        "react-remove-scroll-bar",
        "selectors",
        "tantivy-bitpacker",
        "tantivy-columnar",
        "tantivy-common",
        "tantivy-query-grammar",
        "tantivy-sstable",
        "tantivy-stacker",
        "tantivy-tokenizer-api",
        "type1-encoding-parser",
    }
)
RULE = "=" * 78

HEADER = """Third-party licences and notices

These are the licence and notice texts of the third-party parts that ship with this copy of Lumen. Lumen's own
licence is in the file LICENSE. A text that several parts carry is written once, under the names of all of them.
"""
UNTEXTED = "Parts whose package carries no licence text"


def is_text(path: Path) -> bool:
    name, folder = path.name.lower(), path.parent.name.lower()
    return path.is_file() and path.suffix.lower() not in CODE and (name.startswith(PREFIXES) or folder in TEXT_FOLDERS)


def texts_in(folder: Path) -> list[str]:
    paths = [path for path in folder.rglob("*") if "node_modules" not in path.relative_to(folder).parts]
    return [path.read_text(encoding="utf-8", errors="replace") for path in sorted(paths) if is_text(path)]


def sqlite_notice(crates: list[dict[str, Any]]) -> list[str]:
    for package in crates:
        if package["name"] == "libsqlite3-sys":
            header = Path(package["manifest_path"]).parent / "sqlite3/sqlite3.h"
            if comment := re.search(r"/\*.*?\*/", header.read_text(encoding="utf-8"), re.DOTALL):
                return [comment[0]]
    return []


def crate_texts(root: Path, targets: list[str]) -> dict[Part, list[str]]:
    crates = [
        package
        for metadata in third_party.cargo_metadata(root, targets)
        for package in third_party.shipped_crates(metadata)
        if package["source"]
    ]
    found = {third_party.crate_part(package): texts_in(Path(package["manifest_path"]).parent) for package in crates}
    for part in third_party.native_parts(crates, targets):
        found[part] = sqlite_notice(crates) if part.name == "SQLite" else []
    return found


def web_texts(root: Path, node_modules: list[Path]) -> dict[Part, list[str]]:
    installed = {
        (package.get("name", ""), package.get("version", "")): (folder, third_party.npm_licence(package))
        for folder, package in third_party.npm_packages(node_modules)
    }
    found = {}
    for name, version in third_party.shipped_npm((root / "web/pnpm-lock.yaml").read_text(encoding="utf-8")):
        folder, licence = installed.get((name, version), (None, third_party.UNKNOWN))
        part = Part(name, version, licence, f"https://www.npmjs.com/package/{name}/v/{version}")
        found[part] = texts_in(folder) if folder else []
    return found


def normalised(text: str) -> str:
    return "\n".join(line.rstrip() for line in text.splitlines()).strip("\n")


def label(part: Part) -> str:
    return f"{part.name} {part.version} ({part.licence})"


def document(found: dict[Part, list[str]]) -> str:
    users: dict[str, list[str]] = {}
    for part in sorted(found):
        for text in dict.fromkeys(map(normalised, found[part])):
            users.setdefault(text, []).append(label(part))
    blocks = [HEADER]
    blocks += [f"{RULE}\nUsed by: {', '.join(names)}\n{RULE}\n\n{text}\n" for text, names in users.items()]
    if bare := [f"- {label(part)}: {part.source}" for part in sorted(found) if not found[part]]:
        blocks.append("\n".join([RULE, UNTEXTED, RULE, "", *bare, ""]))
    return "\n".join(blocks)


def main(argv: list[str] | None = None, root: Path = ROOT) -> int:
    parser = argparse.ArgumentParser(description="Write the licence texts of the third-party parts that ship")
    parser.add_argument("output", type=Path)
    parser.add_argument("--target", action="append", choices=TARGETS, help="include the binary built for this target")
    parser.add_argument("--web", action="store_true", help="include the web interface")
    args = parser.parse_args(argv)
    if not args.target and not args.web:
        parser.error("name what ships: --target, --web or both")
    found = crate_texts(root, args.target) if args.target else {}
    if args.web:
        found |= web_texts(root, [root / "web/node_modules"])
    if new := [label(part) for part, texts in sorted(found.items()) if not texts and part.name not in WITHOUT_TEXT]:
        print(f"no licence text for: {', '.join(new)}", file=sys.stderr)
        return 1
    args.output.write_text(document(found), encoding="utf-8", newline="\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
