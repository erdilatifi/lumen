import contextlib
import hashlib
import os
import shutil
import signal
import subprocess
import time
from pathlib import Path
from typing import Any

from proof import servers, wait_until
from tray_proof import Screen
from update_proof import RETURN, TAB, Keyboard, pick_folder, width


def digest(image: Path) -> str:
    with image.open("rb") as opened:
        return hashlib.file_digest(opened, "sha256").hexdigest()


def windows_of_lumen() -> list[int]:
    found = subprocess.run(["pgrep", "-x", "lumen-desktop"], capture_output=True).stdout.split()
    return [int(process) for process in found]


class LinuxDesktop:
    platform = "linux-x86_64"
    kind = "appimage"

    def __init__(self, folder: Path, old: Path) -> None:
        assert not windows_of_lumen(), "Lumen already runs on this computer"
        self.program = folder / "Lumen.AppImage"
        shutil.copy(old, self.program)
        self.program.chmod(0o755)
        self.unpacked = folder / "unpacked"
        self.known: dict[tuple[int, int, int], str] = {}
        self.screen = Screen()
        self.keyboard = Keyboard(self.screen)

    def unpack(self) -> Path:
        name = digest(self.program)
        place = self.unpacked / name
        if not place.exists():
            place.mkdir(parents=True)
            subprocess.run([self.program, "--appimage-extract"], cwd=place, check=True, stdout=subprocess.DEVNULL)
        return place / "squashfs-root/usr/bin/lumen"

    def lumen(self, *arguments: str) -> str:
        return subprocess.run([self.unpack(), *arguments], check=True, stdout=subprocess.PIPE, text=True).stdout

    def version(self) -> str:
        try:
            found = self.program.stat()
            seen = (found.st_ino, found.st_size, found.st_mtime_ns)
            if seen not in self.known:
                self.known[seen] = self.lumen("--version").split()[-1]
            return self.known[seen]
        except (OSError, subprocess.CalledProcessError):
            return ""

    def agree(self) -> None:
        wait_until("a question", 120, lambda: bool(self.questions()))
        time.sleep(0.5)
        question = self.questions()[0]
        self.keyboard.press(question, RETURN)
        wait_until("the question to close", 20, lambda: question not in self.screen.windows())

    def questions(self) -> list[int]:
        return [window for window in self.screen.windows() if width(self.screen, window) < 1000]

    def pick_folder(self, folder: Path) -> None:
        pick_folder(self.screen, self.keyboard, folder)

    def ask_to_go_back(self, computer: Any) -> None:
        def given_up() -> bool:
            if any("?log=" in page for page in computer.noted("page ")):
                return True
            for server in computer.noted("server started pid=")[-1:]:
                with contextlib.suppress(ProcessLookupError):
                    os.kill(int(server), signal.SIGKILL)
            return False

        wait_until("the failure screen", 120, given_up)
        time.sleep(1)
        (window,) = self.screen.windows()
        self.keyboard.press(window, TAB)
        self.keyboard.press(window, RETURN)
        self.agree()

    def kill_first_start(self) -> None:
        subprocess.run(["pkill", "-KILL", "-f", "--", "--first-start$"])

    def kill(self) -> None:
        for process in windows_of_lumen():
            with contextlib.suppress(ProcessLookupError):
                os.kill(process, signal.SIGKILL)
        wait_until("every window and server to be gone", 30, lambda: not windows_of_lumen() and servers() == 0)

    def show_windows(self) -> None:
        print(f"windows: {[(window, width(self.screen, window)) for window in self.screen.windows()]}")
