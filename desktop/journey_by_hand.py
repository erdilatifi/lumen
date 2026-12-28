import contextlib
import os
import shutil
import signal
import subprocess
from pathlib import Path

from proof import servers, wait_until


def windows_of_lumen() -> list[int]:
    found = subprocess.run(["pgrep", "-x", "lumen-desktop"], capture_output=True).stdout.split()
    return [int(process) for process in found]


class HandInstalled:
    def __init__(self, folder: Path, package: Path) -> None:
        assert not windows_of_lumen(), "Lumen already runs on this computer"
        self.debian = package.suffix == ".deb"
        self.platform = "linux-x86_64" if self.debian else "macos-aarch64"
        self.kind = "deb" if self.debian else "app"
        self.app = folder / "Lumen.app"
        programs = Path("/usr/bin") if self.debian else self.app / "Contents/MacOS"
        self.program = programs / "lumen-desktop"
        self.server = programs / "lumen"
        assert not self.program.exists(), "Lumen is already on this computer"
        self.install(package)

    def install(self, package: Path) -> None:
        if self.debian:
            command = ["sudo", "apt-get", "install", "-y", "--allow-downgrades", package]
            subprocess.run(command, check=True, stdout=subprocess.DEVNULL)
        else:
            shutil.rmtree(self.app, ignore_errors=True)
            subprocess.run(["tar", "-xf", package, "-C", self.app.parent], check=True)

    def lumen(self, *arguments: str) -> str:
        return subprocess.run([self.server, *arguments], check=True, stdout=subprocess.PIPE, text=True).stdout

    def version(self) -> str:
        return self.lumen("--version").split()[-1]

    def kill(self) -> None:
        for process in windows_of_lumen():
            with contextlib.suppress(ProcessLookupError):
                os.kill(process, signal.SIGKILL)
        wait_until("every window and server to be gone", 30, lambda: not windows_of_lumen() and servers() == 0)

    def show_windows(self) -> None:
        print(f"windows of Lumen: {windows_of_lumen()}")
