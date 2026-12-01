import hashlib
import io
import os
import shutil
import subprocess
import sys
import tarfile
import threading
import zipfile
from collections.abc import Iterator
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[2]
VERSION = "v9.9.9"
SH = shutil.which("sh")
POWERSHELL = shutil.which("powershell") or shutil.which("pwsh")


class QuietHandler(SimpleHTTPRequestHandler):
    def log_message(self, format: str, *args: object) -> None:
        pass


@pytest.fixture
def served(tmp_path: Path) -> Iterator[tuple[Path, str]]:
    root = tmp_path / "release"
    root.mkdir()
    server = ThreadingHTTPServer(("127.0.0.1", 0), partial(QuietHandler, directory=str(root)))
    threading.Thread(target=server.serve_forever, daemon=True).start()
    yield root, f"http://127.0.0.1:{server.server_address[1]}"
    server.shutdown()


def tar_archive(package: str) -> bytes:
    buffer = io.BytesIO()
    with tarfile.open(fileobj=buffer, mode="w:gz") as archive:
        for name, text in [("lumen", "#!/bin/sh\necho lumen\n"), ("configs/pipelines/default.yaml", "name: default\n")]:
            data = text.encode()
            info = tarfile.TarInfo(f"{package}/{name}")
            info.size = len(data)
            info.mode = 0o755
            archive.addfile(info, io.BytesIO(data))
    return buffer.getvalue()


def zip_archive(package: str) -> bytes:
    buffer = io.BytesIO()
    with zipfile.ZipFile(buffer, "w") as archive:
        archive.writestr(f"{package}/lumen.exe", "lumen")
        archive.writestr(f"{package}/configs/pipelines/default.yaml", "name: default\n")
    return buffer.getvalue()


def publish(root: Path, name: str, data: bytes, digest: bytes | None = None) -> None:
    (root / name).write_bytes(data)
    listed = hashlib.sha256(digest if digest is not None else data).hexdigest()
    (root / "SHA256SUMS.txt").write_text(f"{listed}  {name}\n", encoding="utf-8")


def fake_uname(tmp_path: Path, system: str, machine: str) -> Path:
    tools = tmp_path / "tools"
    tools.mkdir()
    script = tools / "uname"
    script.write_text(
        f'#!/bin/sh\ncase "$1" in -s) echo {system} ;; -m) echo {machine} ;; esac\n',
        encoding="utf-8",
        newline="\n",
    )
    script.chmod(0o755)
    return tools


def run_sh(tmp_path: Path, base: str, tools: Path) -> subprocess.CompletedProcess[str]:
    assert SH is not None
    command = 'PATH="$(cd "$1" && pwd):$PATH" exec sh "$2"'
    env = {
        **os.environ,
        "LUMEN_VERSION": VERSION,
        "LUMEN_DOWNLOAD_BASE": base,
        "LUMEN_INSTALL_DIR": str(tmp_path / "installed"),
    }
    return subprocess.run(
        [SH, "-c", command, "sh", str(tools), str(ROOT / "install.sh")],
        env=env,
        capture_output=True,
        text=True,
        check=False,
    )


def run_ps(tmp_path: Path, base: str, arch: str) -> subprocess.CompletedProcess[str]:
    assert POWERSHELL is not None
    env = {
        **{k: v for k, v in os.environ.items() if k.upper() != "PSMODULEPATH"},
        "LUMEN_VERSION": VERSION,
        "LUMEN_DOWNLOAD_BASE": base,
        "LUMEN_INSTALL_DIR": str(tmp_path / "installed"),
        "PROCESSOR_ARCHITECTURE": arch,
    }
    return subprocess.run(
        [POWERSHELL, "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", str(ROOT / "install.ps1")],
        env=env,
        capture_output=True,
        text=True,
        check=False,
    )


needs_sh = pytest.mark.skipif(SH is None, reason="no sh")
needs_powershell = pytest.mark.skipif(
    POWERSHELL is None or sys.platform != "win32", reason="install.ps1 targets Windows"
)
LINUX = f"lumen-{VERSION}-x86_64-unknown-linux-gnu"
WINDOWS = f"lumen-{VERSION}-x86_64-pc-windows-msvc"


@needs_sh
def test_sh_installs_the_package(tmp_path: Path, served: tuple[Path, str]) -> None:
    root, base = served
    publish(root, f"{LINUX}.tar.gz", tar_archive(LINUX))
    result = run_sh(tmp_path, base, fake_uname(tmp_path, "Linux", "x86_64"))
    assert result.returncode == 0, result.stderr
    assert (tmp_path / "installed" / "lumen").is_file()
    assert (tmp_path / "installed" / "configs" / "pipelines" / "default.yaml").is_file()
    assert "export PATH=" in result.stdout


@needs_sh
def test_sh_refuses_a_checksum_mismatch(tmp_path: Path, served: tuple[Path, str]) -> None:
    root, base = served
    publish(root, f"{LINUX}.tar.gz", tar_archive(LINUX), digest=b"other")
    result = run_sh(tmp_path, base, fake_uname(tmp_path, "Linux", "x86_64"))
    assert result.returncode != 0
    assert "checksum mismatch" in result.stderr
    assert not (tmp_path / "installed").exists()


@needs_sh
def test_sh_refuses_an_unknown_platform(tmp_path: Path, served: tuple[Path, str]) -> None:
    _, base = served
    result = run_sh(tmp_path, base, fake_uname(tmp_path, "FreeBSD", "riscv64"))
    assert result.returncode != 0
    assert "no release archive for FreeBSD riscv64" in result.stderr


@needs_powershell
def test_ps_installs_the_package(tmp_path: Path, served: tuple[Path, str]) -> None:
    root, base = served
    publish(root, f"{WINDOWS}.zip", zip_archive(WINDOWS))
    result = run_ps(tmp_path, base, "AMD64")
    assert result.returncode == 0, result.stderr
    assert (tmp_path / "installed" / "lumen.exe").is_file()
    assert (tmp_path / "installed" / "configs" / "pipelines" / "default.yaml").is_file()


@needs_powershell
def test_ps_refuses_a_checksum_mismatch(tmp_path: Path, served: tuple[Path, str]) -> None:
    root, base = served
    publish(root, f"{WINDOWS}.zip", zip_archive(WINDOWS), digest=b"other")
    result = run_ps(tmp_path, base, "AMD64")
    assert result.returncode != 0
    assert "checksum mismatch" in result.stderr
    assert not (tmp_path / "installed").exists()


@needs_powershell
def test_ps_refuses_an_unknown_platform(tmp_path: Path, served: tuple[Path, str]) -> None:
    _, base = served
    result = run_ps(tmp_path, base, "ARM64")
    assert result.returncode != 0
    assert "no release archive for Windows ARM64" in result.stderr
