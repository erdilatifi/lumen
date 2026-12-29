import atexit
import contextlib
import ctypes
import json
import os
import subprocess
import time
import urllib.request
import winreg
from pathlib import Path
from typing import Any

from install_proof import PROGRAM, install, press, running, show_windows, text_of, user32, windows
from proof import servers, wait_until

DEBUGGING_PORT = 17844
DEBUGGING = f"--remote-debugging-port={DEBUGGING_PORT} --remote-allow-origins=*"
HIVES = (winreg.HKEY_CURRENT_USER, winreg.HKEY_LOCAL_MACHINE)
BROWSER_ARGUMENTS = r"Software\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments"
PROGRAM_NAME = "lumen-desktop.exe"
WM_SETTEXT = 0x000C
CLICK_BUTTON = 0x0466
OFFER = (1004,)
AGREE = (1000, 1)
FOLDER_FIELD = 0x0480
SELECT_FOLDER = 1
EVALUATE = """
const page = new WebSocket(process.argv[1])
page.onopen = () => page.send(JSON.stringify({ id: 1, method: 'Runtime.evaluate',
  params: { expression: process.argv[2] } }))
page.onmessage = (answer) => { console.log(answer.data); page.close() }
page.onerror = () => process.exit(1)
"""


def class_of(window: int) -> str:
    buffer = ctypes.create_unicode_buffer(256)
    user32.GetClassNameW(window, buffer, len(buffer))
    return buffer.value


def dialogs() -> list[int]:
    return [window for window in windows(None) if class_of(window) == "#32770" and user32.IsWindowVisible(window)]


def child(window: int, number: int, kind: str) -> int:
    found = [one for one in windows(window) if user32.GetDlgCtrlID(one) == number and class_of(one) == kind]
    return found[0] if found else 0


def allow_debugging(program: str) -> None:
    forbid_debugging(program)
    assert os.environ.get("GITHUB_ACTIONS") == "true", "the Windows journey opens a debugging port and runs on CI only"
    for hive in HIVES:
        with winreg.CreateKey(hive, BROWSER_ARGUMENTS) as key:
            winreg.SetValueEx(key, program, 0, winreg.REG_SZ, DEBUGGING)
    atexit.register(forbid_debugging, program)


def forbid_debugging(program: str) -> None:
    for hive in HIVES:
        with (
            contextlib.suppress(FileNotFoundError, PermissionError),
            winreg.OpenKey(hive, BROWSER_ARGUMENTS, access=winreg.KEY_SET_VALUE) as key,
        ):
            winreg.DeleteValue(key, program)


class WindowsDesktop:
    platform = "windows-x86_64"
    kind = "nsis"

    def __init__(self, folder: Path, old: Path) -> None:
        allow_debugging(PROGRAM_NAME)
        assert not PROGRAM.exists(), "Lumen is already on this computer"
        self.folder = folder
        install(old)
        self.program = PROGRAM / PROGRAM_NAME
        self.known: dict[tuple[int, int], str] = {}

    def lumen(self, *arguments: str) -> str:
        command = [PROGRAM / "lumen.exe", *arguments]
        return subprocess.run(command, check=True, stdout=subprocess.PIPE, text=True).stdout

    def version(self) -> str:
        try:
            found = (PROGRAM / "lumen.exe").stat()
            seen = (found.st_size, found.st_mtime_ns)
            if seen not in self.known:
                self.known[seen] = self.lumen("--version").split()[-1]
            return self.known[seen]
        except (OSError, subprocess.CalledProcessError):
            return ""

    def questions(self) -> list[int]:
        return [window for window in dialogs() if text_of(window) == "Lumen"]

    def take_offer(self) -> None:
        self.answer(OFFER)

    def agree(self) -> None:
        self.answer(AGREE)

    def answer(self, buttons: tuple[int, ...]) -> None:
        wait_until("a question", 120, lambda: bool(self.questions()))
        time.sleep(0.5)
        question = self.questions()[0]
        for button in buttons:
            user32.PostMessageW(question, CLICK_BUTTON, button, 0)
        wait_until("the question to close", 20, lambda: question not in self.questions())

    def pick_folder(self, folder: Path) -> None:
        def choosers() -> list[int]:
            return [window for window in dialogs() if child(window, FOLDER_FIELD, "Edit")]

        wait_until("the choice of a folder", 60, lambda: bool(choosers()))
        time.sleep(1)
        chooser = choosers()[0]
        user32.SendMessageW(child(chooser, FOLDER_FIELD, "Edit"), WM_SETTEXT, 0, ctypes.c_wchar_p(str(folder)))
        press(child(chooser, SELECT_FOLDER, "Button"))
        wait_until("the choice to be made", 30, lambda: chooser not in choosers())

    def ask_to_go_back(self, computer: Any) -> None:
        def asked() -> bool:
            with contextlib.suppress(OSError, AssertionError, subprocess.CalledProcessError):
                self.run_in_page(computer.address(), "location.assign(window.lumenEarlierVersion.goBack)")
            time.sleep(1)
            return bool(self.questions())

        wait_until("the page to ask for the earlier version", 60, asked)
        self.agree()

    def run_in_page(self, address: str, script: str) -> None:
        with urllib.request.urlopen(f"http://127.0.0.1:{DEBUGGING_PORT}/json/list", timeout=10) as answer:
            pages = [page for page in json.load(answer) if page["url"].startswith(address)]
        assert pages, f"no page of {address} can be reached"
        subprocess.run(["node", "-e", EVALUATE, pages[0]["webSocketDebuggerUrl"], script], check=True, timeout=30)

    def kill_first_start(self) -> None:
        self.end(PROGRAM_NAME)

    def cut_installation(self, package: str) -> None:
        before = self.program.stat()

        def half_way() -> bool:
            with contextlib.suppress(OSError):
                now = self.program.stat()
                return (now.st_size, now.st_mtime_ns) != (before.st_size, before.st_mtime_ns)
            return True

        wait_until("the installer to replace the program", 240, half_way)
        assert running(package), "the installer had already ended"
        self.end(package)

    def end(self, image: str) -> None:
        subprocess.run(["taskkill", "/F", "/IM", image], capture_output=True)

    def kill(self) -> None:
        self.end(PROGRAM_NAME)
        wait_until("every window and server to be gone", 30, lambda: not running(PROGRAM_NAME) and servers() == 0)

    def show_windows(self) -> None:
        show_windows()
