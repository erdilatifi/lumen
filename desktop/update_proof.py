import argparse
import contextlib
import ctypes
import json
import os
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from pathlib import Path

from proof import App, servers, wait_until
from tray_proof import KEEP_RUNNING, Attributes, Screen, Tray, ended, hidden

NEXT = "9.0.0"
LUMEN = """import hashlib, http.server, json, os, pathlib, sys, threading

version, migration = "VERSION", "MIGRATION"
data = pathlib.Path(os.environ["LUMEN_DATA_DIR"])
database = data / "lumen.db"
if sys.argv[1] == "update":
    with (data / "asked").open("a") as asked:
        asked.write(" ".join(sys.argv[2:]) + "\\n")
    if "--check" in sys.argv:
        choices = data / "asked"
        postponed = "--skip" in choices.read_text() or version == "new"
        offer = {"state": "available", "version": "9.0.0", "notes": "n", "security": False, "postponed": postponed}
        print(json.dumps(offer))
    elif "--download" in sys.argv:
        package = data / "updates/Lumen_9.0.0.AppImage"
        digest = hashlib.sha256(package.read_bytes()).hexdigest()
        print(json.dumps({"state": "ready", "version": "9.0.0", "path": str(package), "sha256": digest}))
    sys.exit()
if sys.argv[1] == "backup":
    saved = pathlib.Path(sys.argv[2])
    saved.mkdir()
    (saved / "lumen.db").write_text(database.read_text())
    sys.exit()

sys.stdin.readline()
if version == "new":
    database.write_text("half migrated")
    if migration == "fails":
        sys.exit("Error: the migration failed")
    database.write_text("migrated")
elif not database.exists():
    database.write_text("old")
PAGE = b'''<script>
setInterval(async () => {
  if ((await fetch('/wanted')).status === 200) location.assign(window.lumenEarlierVersion.goBack)
}, 300)
</script>'''


class Page(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        wanted = data / "wanted"
        found = self.path != "/wanted" or wanted.exists()
        if self.path == "/wanted" and found:
            wanted.unlink()
        body = b"[]" if self.path.startswith("/v1/") else PAGE
        self.send_response(200 if found else 404)
        self.send_header("content-type", "text/html")
        self.send_header("content-length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_):
        pass


server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Page)
threading.Thread(target=server.serve_forever, daemon=True).start()
print("127.0.0.1:%d" % server.server_port, flush=True)
sys.stdin.read()
os._exit(0)
"""
RETURN = 0xFF0D
ESCAPE = 0xFF1B
NARROWER_THAN_LUMEN = 1000
LARGE_MB = 200


class Keyboard:
    def __init__(self, screen: Screen) -> None:
        self.screen = screen
        self.test = ctypes.CDLL("libXtst.so.6")

    def press(self, window: int, symbol: int) -> None:
        x, display = self.screen.x, self.screen.display
        x.XSetInputFocus(display, ctypes.c_ulong(window), 1, ctypes.c_ulong(0))
        key = x.XKeysymToKeycode(display, ctypes.c_ulong(symbol))
        for down in (1, 0):
            self.test.XTestFakeKeyEvent(display, key, down, ctypes.c_ulong(0))
        x.XSync(display, 0)

    def answer(self, symbol: int) -> None:
        window = dialog(self.screen)
        self.press(window, symbol)
        wait_until("the question to close", 10, lambda: window not in self.screen.windows())


def width(screen: Screen, window: int) -> int:
    attributes = Attributes()
    screen.x.XGetWindowAttributes(screen.display, ctypes.c_ulong(window), ctypes.byref(attributes))
    return attributes.before[2]


def questions(screen: Screen) -> list[int]:
    return [window for window in screen.windows() if width(screen, window) < NARROWER_THAN_LUMEN]


def dialog(screen: Screen) -> int:
    wait_until("a question", 30, lambda: bool(questions(screen)))
    return questions(screen)[0]


class Computer:
    def __init__(self, folder: Path, window: Path, *, starts: bool = True, migrates: bool = True) -> None:
        self.folder = folder
        self.data = folder / "data"
        (self.data / "updates").mkdir(parents=True)
        (self.data / "indexes").mkdir()
        (self.data / "indexes/one").write_text("old index")
        (self.data / "desktop-settings").write_text("keep-running=true\n")
        self.starts = folder / "starts"
        self.starts.touch()
        self.image = folder / "Lumen.AppImage"
        self.package = self.data / f"updates/Lumen_{NEXT}.AppImage"
        self.old = self.write_image(self.image, "old", window, "works")
        self.new = self.write_image(self.package, "new", window, "works" if migrates else "fails", starts)
        self.environment = {**os.environ, "LUMEN_DATA_DIR": str(self.data)}
        self.apps: list[subprocess.Popen[bytes]] = []

    def write_image(self, image: Path, version: str, window: Path, migration: str, starts: bool = True) -> str:
        mounted = self.folder / version
        programs = mounted / "usr/bin"
        programs.mkdir(parents=True)
        (mounted / "usr/lib/Lumen").mkdir(parents=True)
        shutil.copy(window, programs / "lumen-desktop")
        lumen = programs / "lumen"
        text = LUMEN.replace("VERSION", version).replace("MIGRATION", migration)
        lumen.write_text(f"#!{sys.executable} -I\n{text}", encoding="utf-8")
        lumen.chmod(0o755)
        run = f'export APPDIR="{mounted}" APPIMAGE="$0"\nexec "{programs}/lumen-desktop" "$@"\n'
        image.write_text(f'#!/bin/sh\necho "{version} $*" >> "{self.starts}"\n{run if starts else "exit 1"}\n')
        image.chmod(0o755)
        return image.read_text()

    def start(self, *arguments: str) -> None:
        app = subprocess.Popen([self.image, *arguments], env=self.environment, start_new_session=True)
        self.apps.append(app)

    def step(self) -> str:
        try:
            return json.loads((self.folder / "data-before-update/state.json").read_text())["step"]
        except (OSError, ValueError):
            return ""

    def database(self) -> str:
        try:
            return (self.data / "lumen.db").read_text()
        except OSError:
            return ""

    def started(self) -> list[str]:
        return self.starts.read_text().splitlines()

    def noted(self, line: str) -> bool:
        log = self.data / "desktop.log"
        return log.exists() and line in log.read_text()

    def serves(self, image: str, database: str) -> bool:
        return self.image.read_text() == image and self.database() == database and self.noted("page http")

    def kill(self) -> None:
        for app in self.apps:
            with contextlib.suppress(ProcessLookupError):
                os.killpg(app.pid, signal.SIGKILL)
            app.wait()
        self.apps.clear()
        wait_until("every process to be gone", 20, lambda: servers() == 0 and not self.running())

    def running(self) -> bool:
        found = subprocess.run(["pgrep", "-f", f"^{self.folder}/(old|new)/usr/bin"], capture_output=True)
        return bool(found.stdout.split())


def is_back(computer: Computer) -> None:
    wait_until("the old version and its data", 60, lambda: computer.serves(computer.old, "old"))
    assert (computer.data / "indexes/one").read_text() == "old index"


def updates_while_hidden(program: Path, folder: Path, screen: Screen, keyboard: Keyboard) -> None:
    computer = Computer(folder, program)
    computer.start("--background")
    try:
        for _ in ("the offer", "the last question"):
            question = dialog(screen)
            assert len(screen.windows()) == 1, "the updater brought the hidden window back"
            keyboard.press(question, RETURN)
            wait_until("the question to close", 10, lambda closed=question: closed not in screen.windows())
        wait_until("the new version to be kept", 60, lambda: computer.step() == "kept")
        assert computer.serves(computer.new, "migrated")
        assert computer.started()[-1] == "new --background", "the new program would not stay in the tray"
        time.sleep(1)
        assert not screen.windows(), "the update brought the hidden window back"
        print("update: a window hidden in the tray offers it, installs it and starts the new program, still hidden")
        asked_to_go_back(computer, screen, keyboard)
    finally:
        computer.kill()


def asked_to_go_back(computer: Computer, screen: Screen, keyboard: Keyboard) -> None:
    (computer.data / "lumen.db").write_text("work since the update")
    (computer.data / "wanted").touch()
    keyboard.answer(RETURN)
    chosen = Path(tempfile.gettempdir(), f"lumenchosen{os.getpid()}")
    chosen.mkdir()
    try:
        pick_folder(screen, keyboard, chosen)
        keyboard.answer(RETURN)
        is_back(computer)
        exported = chosen / f"lumen-{NEXT}/lumen.db"
        assert exported.read_text() == "work since the update", "the work was not exported"
    finally:
        shutil.rmtree(chosen)
    kept = computer.folder / "data-before-update/newer-data/lumen.db"
    assert kept.read_text() == "work since the update", "the newer data was not kept"
    keyboard.answer(RETURN)
    time.sleep(1)
    assert not questions(screen), "the update was offered again at once"
    assert "--json --later" in (computer.data / "asked").read_text(), "the update is offered at the next start"
    print("go back: it is asked twice, saves the later work first and returns to the old version and data")


def choosers(screen: Screen) -> list[int]:
    return [window for window in screen.windows(b"Select Folder") if width(screen, window) > 100]


def pick_folder(screen: Screen, keyboard: Keyboard, folder: Path) -> None:
    wait_until("the choice of a folder", 30, lambda: bool(choosers(screen)))
    chooser = choosers(screen)[0]
    time.sleep(1)
    for letter in str(folder):
        keyboard.press(chooser, ord(letter))
        time.sleep(0.2)
    keyboard.press(chooser, RETURN)
    wait_until("the choice to be made", 10, lambda: chooser not in choosers(screen))


def fails(program: Path, folder: Path, screen: Screen, keyboard: Keyboard, **version: bool) -> None:
    computer = Computer(folder, program, **version)
    computer.start()
    try:
        keyboard.answer(RETURN)
        keyboard.answer(RETURN)
        wait_until("the update to be undone", 60, lambda: computer.step() == "returned")
        is_back(computer)
        keyboard.answer(RETURN)
        wait_until("the update to be forgotten", 10, lambda: computer.step() == "")
        assert computer.started()[-1].startswith("old"), computer.started()
        assert f"--json --skip {NEXT}" in (computer.data / "asked").read_text(), "the broken version is offered again"
        print(f"{version}: the old version and its data came back without a question")
    finally:
        computer.kill()


def cut(program: Path, folder: Path, keyboard: Keyboard, after: float, **version: bool) -> str:
    computer = Computer(folder, program, **version)
    (computer.data / "indexes/large").write_bytes(os.urandom(1 << 20) * LARGE_MB)
    computer.start()
    try:
        keyboard.answer(RETURN)
        keyboard.answer(RETURN)
        time.sleep(after)
        step = computer.step() or ("copying" if (folder / "data-before-update.new").exists() else "before")
        computer.kill()
        assert computer.image.read_text() in (computer.old, computer.new), "the program file is damaged"
        if not version.get("starts", True) and computer.image.read_text() == computer.new:
            assert (folder / "data-before-update/data/lumen.db").read_text() == "old", "the old data is lost"
            return f"{step}: the old data is in the copy, the program cannot start"
        computer.start()
        both = [(computer.old, "old"), (computer.new, "migrated")]
        wait_until("a version with its data", 60, lambda: any(computer.serves(*one) for one in both))
        wait_until("an end", 60, lambda: computer.step() in ("", "kept", "returned"))
        assert any(computer.serves(*one) for one in both), (computer.started(), computer.database())
        if version:
            is_back(computer)
        return f"{step}: {computer.started()[-1].split()[0]} version with its data"
    finally:
        computer.kill()


def cuts(program: Path, keyboard: Keyboard, count: int) -> None:
    for version in ({}, {"migrates": False}, {"starts": False}):
        for number in range(count):
            with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
                after = number / count
                print(f"killed after {after:.2f} s {version}: {cut(program, Path(folder), keyboard, after, **version)}")


def the_tray_still_works(program: Path, folder: Path, tray: Tray, screen: Screen, keyboard: Keyboard) -> None:
    computer = Computer(folder, program)
    data = computer.data
    (data / "desktop-settings").unlink()
    app = App(computer.image, data)
    try:
        app.wait_for("page http", 1)
        wait_until("the window behind the question", 30, lambda: len(screen.windows()) == 2)
        keyboard.answer(ESCAPE)
        wait_until("the choice to be asked later", 10, lambda: "--json --later" in (data / "asked").read_text())
        tray.click(KEEP_RUNNING)
        settings = data / "desktop-settings"
        wait_until("the choice on disk", 10, lambda: settings.exists() and "keep-running=true" in settings.read_text())
        screen.close_window()
        hidden(screen, app)
        tray.click("Quit Lumen")
        ended(app, "quitting from the tray")
        print("update: with the Updates menu the window still hides and the tray still quits")
    finally:
        app.end()


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("program", type=Path, help="a window built with LUMEN_UPDATE_KEY")
    parser.add_argument("--cuts", type=int, default=5, help="how often everything is killed for each kind of version")
    options = parser.parse_args()
    program = options.program.resolve()
    assert servers() == 0, "a lumen process already runs on this computer"
    screen = Screen()
    keyboard = Keyboard(screen)
    tray = Tray()
    tray.show(True)
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
        the_tray_still_works(program, Path(folder), tray, screen, keyboard)
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
        updates_while_hidden(program, Path(folder), screen, keyboard)
    for version in ({"starts": False}, {"migrates": False}):
        with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
            fails(program, Path(folder), screen, keyboard, **version)
    cuts(program, keyboard, options.cuts)


if __name__ == "__main__":
    main()
