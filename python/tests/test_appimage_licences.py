from pathlib import Path

import pytest

from lumen_lab import appimage_licences

ELF = b"\x7fELF\x02"
OWNERS = {"libgtk.so.0": ["libgtk-3-0:amd64"], "libweb.so": ["libweb:amd64", "libweb-extra:amd64"]}
SOURCES = {"libgtk-3-0": "gtk+3.0 3.24.41", "libweb": "webkit2gtk 2.44", "libweb-extra": "webkit2gtk 2.44"}
RUNTIME = {"libfuse3-3": "fuse3 3.14", "squashfuse": "squashfuse 0.5"}


def write(path: Path, data: bytes) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)


def query(*arguments: str) -> str:
    if arguments[0] == "--search":
        name = arguments[1].removeprefix("*/")
        return "".join(f"{package}: /usr/lib/{name}\n" for package in OWNERS.get(name, []))
    return (SOURCES | RUNTIME)[arguments[-1].split(":")[0]]


@pytest.fixture
def system(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> Path:
    monkeypatch.setattr(appimage_licences, "query", query)
    monkeypatch.setattr(appimage_licences, "RUNTIME", tuple(RUNTIME))
    monkeypatch.setattr(appimage_licences, "DOCUMENTS", tmp_path / "doc")
    monkeypatch.setattr(appimage_licences, "COMMON", tmp_path / "common-licenses")
    for package in SOURCES | RUNTIME:
        terms = f"Terms of {package}. See /usr/share/common-licenses/LGPL-2.1."
        write(tmp_path / "doc" / package / "copyright", terms.encode())
    write(tmp_path / "common-licenses/LGPL-2.1", b"The lesser licence.")
    appdir = tmp_path / "Lumen.AppDir"
    write(appdir / "usr/lib/libgtk.so.0", ELF)
    write(appdir / "usr/lib/webkit/libweb.so", ELF)
    write(appdir / "usr/bin/lumen", ELF)
    write(appdir / "usr/bin/lumen-desktop", ELF)
    write(appdir / "AppRun", ELF)
    write(appdir / "AppRun.wrapped", ELF)
    write(appdir / "usr/share/icon.png", b"png")
    return appdir


def test_every_bundled_library_is_listed_with_its_terms_and_source(system: Path, tmp_path: Path) -> None:
    output = tmp_path / "out.txt"
    assert appimage_licences.main([str(system), str(output)]) == 0
    text = output.read_text(encoding="utf-8")
    for package in SOURCES:
        assert f"Terms of {package}." in text
    assert "https://launchpad.net/ubuntu/+source/gtk+3.0/3.24.41" in text
    assert "usr/lib/webkit/libweb.so" in text
    assert text.count("The lesser licence.") == 1
    assert "usr/bin/lumen" not in text


def test_a_library_no_package_owns_fails(system: Path, tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    write(system / "usr/lib/libstray.so", ELF)
    assert appimage_licences.main([str(system), str(tmp_path / "out.txt")]) == 1
    assert "usr/lib/libstray.so" in capsys.readouterr().err
    assert not (tmp_path / "out.txt").exists()


def test_the_code_built_into_the_appimage_runtime_has_its_terms(system: Path, tmp_path: Path) -> None:
    output = tmp_path / "out.txt"
    assert appimage_licences.main([str(system), str(output)]) == 0
    text = output.read_text(encoding="utf-8")
    for package in RUNTIME:
        assert f"Terms of {package}." in text
    assert "https://launchpad.net/ubuntu/+source/fuse3/3.14" in text


def test_a_runtime_part_without_its_copyright_file_fails(
    system: Path, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    (tmp_path / "doc/squashfuse/copyright").unlink()
    assert appimage_licences.main([str(system), str(tmp_path / "out.txt")]) == 1
    assert "no copyright file for squashfuse" in capsys.readouterr().err
