import argparse
import json
import re
import sys
from pathlib import Path
from typing import Any

from lumen_lab import third_party
from lumen_lab.third_party import ROOT, TARGETS, Part

PREFIXES = ("license", "licence", "copying", "notice", "copyright", "unlicense")
TEXT_FOLDERS = ("licenses", "licences")
CODE = {".rs", ".py", ".js", ".mjs", ".cjs", ".ts", ".json", ".toml", ".yml", ".yaml", ".c", ".h", ".go", ".map"}
STORED = Path("python/lumen_lab/licences")
RULE = "=" * 78

PACKAGERS = {
    "windows": (
        Part("NSIS", "3.13", "zlib/libpng", "https://github.com/kichik/nsis"),
        Part("nsis-tauri-utils", "0.6.1", "Apache-2.0 OR MIT", "https://github.com/tauri-apps/nsis-tauri-utils"),
        Part("Microsoft redistributables", "2022", "Microsoft terms", "https://visualstudio.microsoft.com"),
    ),
    "linux": (
        Part("AppImage runtime", "continuous", "MIT", "https://github.com/AppImage/type2-runtime"),
        Part("AppRun", "old", "MIT", "https://github.com/AppImage/AppImageKit"),
        Part("linuxdeploy-plugin-gtk", "master", "MIT", "https://github.com/linuxdeploy/linuxdeploy-plugin-gtk"),
    ),
}

HEADER = """Third-party licences and notices

These are the licence and notice texts of the third-party parts that ship with this copy of Lumen. Lumen's own
licence is in the file LICENSE. A text that several parts carry is written once, under the names of all of them.
"""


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


def borrowed_texts(package: dict[str, Any], crates: list[dict[str, Any]]) -> list[str]:
    repository = package.get("repository")
    for other in sorted(crates, key=lambda crate: (crate["name"], crate["version"])):
        same = repository and other.get("repository") == repository and other.get("license") == package.get("license")
        if same and (texts := texts_in(Path(other["manifest_path"]).parent)):
            origin = f"{other['name']} {other['version']}"
            note = f"This text is from the {origin} package, from the same repository: {repository}"
            return [f"{note}\n\n{text}" for text in texts]
    return []


def crate_texts(root: Path, targets: list[str], desktop: bool) -> dict[Part, list[str]]:
    programs = [(root, "lumen-cli")] + ([(root / "desktop", "lumen-desktop")] if desktop else [])
    crates = [
        package
        for folder, program in programs
        for metadata in third_party.cargo_metadata(folder, targets)
        for package in third_party.shipped_crates(metadata, program)
        if package["source"]
    ]
    found = {
        third_party.crate_part(package): texts_in(Path(package["manifest_path"]).parent)
        or borrowed_texts(package, crates)
        for package in crates
    }
    for part in third_party.native_parts(crates):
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


def packager_parts(targets: list[str]) -> dict[Part, list[str]]:
    chosen = [parts for system, parts in PACKAGERS.items() if any(system in target for target in targets)]
    return {part: [] for parts in chosen for part in parts}


def add_stored(found: dict[Part, list[str]], folder: Path, everything: bool, desktop: bool) -> list[str]:
    index_file = folder / "index.json"
    index = json.loads(index_file.read_text(encoding="utf-8")) if index_file.exists() else {}
    problems = []
    for part in sorted(found):
        if entry := index.pop(f"{part.name} {part.version}", None):
            if found[part]:
                problems.append(f"{part.name} {part.version} carries its own text, remove its stored one")
                continue
            head = f"Source: {entry['source']}\n" + (f"{entry['note']}\n" if "note" in entry else "")
            found[part] = [f"{head}\n{(folder / name).read_text(encoding='utf-8')}" for name in entry["files"]]
    if everything:
        problems += [
            f"{key} no longer ships, remove its stored text"
            for key, entry in index.items()
            if desktop or not entry.get("desktop")
        ]
    return problems + [f"no licence text for {label(part)}: {part.source}" for part in sorted(found) if not found[part]]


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
    return "\n".join(blocks)


def main(argv: list[str] | None = None, root: Path = ROOT) -> int:
    parser = argparse.ArgumentParser(description="Write the licence texts of the third-party parts that ship")
    parser.add_argument("output", type=Path)
    parser.add_argument("--target", action="append", choices=TARGETS, help="include the binary built for this target")
    parser.add_argument("--web", action="store_true", help="include the web interface")
    parser.add_argument("--desktop", action="store_true", help="include the desktop window")
    args = parser.parse_args(argv)
    if not args.target and not args.web:
        parser.error("name what ships: --target, --web or both")
    found = crate_texts(root, args.target, args.desktop) if args.target else {}
    if args.desktop:
        found |= packager_parts(args.target or [])
    if args.web:
        found |= web_texts(root, [root / "web/node_modules"])
    everything = args.web and set(args.target or []) == set(TARGETS)
    if problems := add_stored(found, root / STORED, everything, args.desktop):
        print("\n".join(problems), file=sys.stderr)
        return 1
    args.output.write_text(document(found), encoding="utf-8", newline="\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
