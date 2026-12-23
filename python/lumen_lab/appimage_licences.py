import argparse
import re
import subprocess
import sys
from pathlib import Path

DOCUMENTS = Path("/usr/share/doc")
COMMON = Path("/usr/share/common-licenses")
OWN = {"AppRun", "AppRun.wrapped", "usr/bin/lumen", "usr/bin/lumen-desktop"}
RUNTIME = ("libfuse3-3", "libzstd1", "musl", "squashfuse", "zlib1g")
RULE = "=" * 78

HEADER = """Libraries inside the Lumen AppImage

The AppImage carries the files below, taken from Ubuntu packages. The packaging tools may remove debug symbols and
change the paths a library searches or holds; the source code is not changed. Each package is listed with its
copyright file and the address of its source. You may replace any of these libraries: run the AppImage with
--appimage-extract, change the files and start AppRun.

The start of the AppImage file is the AppImage runtime, which has libfuse, squashfuse, zstd, zlib and musl built
into it. Their entries hold the copyright files of the Ubuntu packages of the same projects. The source of the
runtime and the way to build it with a changed libfuse are at https://github.com/AppImage/type2-runtime.
"""


def query(*arguments: str) -> str:
    return subprocess.run(["dpkg-query", *arguments], capture_output=True, text=True, check=False).stdout


def is_program(path: Path) -> bool:
    if path.is_symlink() or not path.is_file():
        return False
    with path.open("rb") as file:
        return file.read(4) == b"\x7fELF"


def bundled(appdir: Path) -> list[str]:
    names = (path.relative_to(appdir).as_posix() for path in sorted(appdir.rglob("*")) if is_program(path))
    return [name for name in names if name not in OWN]


def owners(name: str) -> list[str]:
    lines = query("--search", f"*/{name}").splitlines()
    return sorted({package.split(":")[0] for line in lines for package in line.rsplit(": ", 1)[0].split(", ")})


def source(package: str) -> str:
    name, version = query("--show", "--showformat=${source:Package} ${source:Version}", package).split()
    return f"https://launchpad.net/ubuntu/+source/{name}/{version}"


def common_texts(copyrights: list[str]) -> list[str]:
    named = {name.rstrip(".") for text in copyrights for name in re.findall(r"common-licenses/([\w.+-]+)", text)}
    return [
        f"{RULE}\n/usr/share/common-licenses/{name}\n{RULE}\n\n{(COMMON / name).read_text(encoding='utf-8')}"
        for name in sorted(named)
        if (COMMON / name).is_file()
    ]


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Write the terms of the libraries an AppImage carries")
    parser.add_argument("appdir", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args(argv)
    files: dict[str, list[str]] = {}
    problems = []
    for name in bundled(args.appdir):
        found = owners(Path(name).name)
        if not found:
            problems.append(f"no package owns {name}")
        for package in found:
            files.setdefault(package, []).append(name)
    for package in RUNTIME:
        files.setdefault(package, []).append("the AppImage runtime")
    problems += [
        f"no copyright file for {package}" for package in files if not (DOCUMENTS / package / "copyright").is_file()
    ]
    if problems:
        print("\n".join(problems), file=sys.stderr)
        return 1
    copyrights = {
        package: (DOCUMENTS / package / "copyright").read_text("utf-8", "replace") for package in sorted(files)
    }
    blocks = [
        f"{RULE}\n{package}\nSource: {source(package)}\nFiles: {', '.join(files[package])}\n{RULE}\n\n{text}"
        for package, text in copyrights.items()
    ]
    document = "\n".join([HEADER, *blocks, *common_texts(list(copyrights.values()))])
    args.output.write_text(document, encoding="utf-8", newline="\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
