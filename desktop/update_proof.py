import argparse
import contextlib
import ctypes
import json
import os
import shutil
import signal
import sqlite3
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from typing import Any

from proof import App, servers, wait_until
from tray_proof import KEEP_RUNNING, Attributes, Screen, Tray, ended, hidden

NEXT = "9.0.0"
LUMEN = """import contextlib, hashlib, http.server, json, os, pathlib, sqlite3, sys, threading, time

version, behaviour, real = "VERSION", "BEHAVIOUR", "REAL"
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
if real:
    if version == "new":
        with contextlib.closing(sqlite3.connect(database)) as newer:
            newer.execute("PRAGMA user_version = 999")
    os.execv(real, [real, *sys.argv[1:]])
if sys.argv[1] == "backup":
    saved = pathlib.Path(sys.argv[2])
    if (data / "broken").exists():
        sys.exit("Error: the data cannot be read")
    saved.mkdir()
    (saved / "lumen.db").write_text(database.read_text())
    sys.exit()

sys.stdin.readline()
if (data / "broken").exists():
    sys.exit("Error: the server is broken")
if version == "new":
    database.write_text("half migrated")
    if behaviour == "fails to migrate":
        sys.exit("Error: the migration failed")
    database.write_text("migrated")
elif not database.exists():
    database.write_text("old")
elif database.read_text() != "old":
    sys.exit("Error: the database was last used by a newer Lumen")
PAGE = b'''<script>
setInterval(async () => {
  if ((await fetch('/wanted')).status === 200) location.assign(window.lumenEarlierVersion.goBack)
}, 300)
</script>'''


class Page(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        if behaviour == "does not answer":
            time.sleep(600)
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
TAB = 0xFF09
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
    def __init__(self, folder: Path, window: Path, new: str = "works", real: str = "") -> None:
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
        self.old = self.write_image(self.image, "old", window, "works", real)
        self.new = self.write_image(self.package, "new", window, new, real)
        self.environment = {**os.environ, "LUMEN_DATA_DIR": str(self.data)}
        self.apps: list[subprocess.Popen[bytes]] = []

    def write_image(self, image: Path, version: str, window: Path, behaviour: str, real: str) -> str:
        mounted = self.folder / version
        programs = mounted / "usr/bin"
        programs.mkdir(parents=True)
        shipped = mounted / "usr/lib/Lumen"
        shipped.mkdir(parents=True)
        for part in ("web", "configs"):
            (shipped / part).symlink_to(Path(__file__).resolve().parents[1] / part)
        shutil.copy(window, programs / "lumen-desktop")
        lumen = programs / "lumen"
        text = LUMEN.replace("VERSION", version).replace("BEHAVIOUR", behaviour).replace("REAL", real)
        lumen.write_text(f"#!{sys.executable} -I\n{text}", encoding="utf-8")
        lumen.chmod(0o755)
        run = f'export APPDIR="{mounted}" APPIMAGE="$0"\nexec "{programs}/lumen-desktop" "$@"\n'
        if behaviour == "does not start":
            run = "exit 1"
        image.write_text(f'#!/bin/sh\necho "{version} $*" >> "{self.starts}"\n{run}\n')
        image.chmod(0o755)
        return image.read_text()

    def start(self, *arguments: str) -> None:
        app = subprocess.Popen([self.image, *arguments], env=self.environment, start_new_session=True)
        self.apps.append(app)

    def state(self) -> dict[str, Any]:
        try:
            return json.loads((self.folder / "data-before-update/state.json").read_text())
        except (OSError, ValueError):
            return {}

    def step(self) -> str:
        return self.state().get("step", "")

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
    opened = folder / "opened.md"
    opened.write_text("# Opened\n", encoding="utf-8")
    computer.start("--background", str(opened))
    try:
        for _ in ("the offer", "the last question"):
            question = dialog(screen)
            assert len(screen.windows()) == 1, "the updater brought the hidden window back"
            keyboard.press(question, RETURN)
            wait_until("the question to close", 10, lambda closed=question: closed not in screen.windows())
        wait_until("the new version to be kept", 60, lambda: computer.step() == "kept")
        wait_until("the new version in its place", 10, lambda: computer.serves(computer.new, "migrated"))
        assert computer.started()[-1] == "new --first-start", "the new program would hide or add the opened file again"
        wait_until("the window of the new version", 10, lambda: bool(screen.windows()))
        print("update: a window hidden in the tray offers it, installs it and shows the new version")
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


def fails(program: Path, folder: Path, keyboard: Keyboard, new: str) -> None:
    computer = Computer(folder, program, new)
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
        print(f"a new version that {new}: the old version and its data came back without a question")
    finally:
        computer.kill()


def fails_later(program: Path, folder: Path, screen: Screen, keyboard: Keyboard) -> None:
    computer = Computer(folder, program)
    computer.start()
    try:
        keyboard.answer(RETURN)
        keyboard.answer(RETURN)
        wait_until("the new version in its place", 60, lambda: computer.serves(computer.new, "migrated"))
        (computer.data / "broken").touch()
        subprocess.run(["pkill", "-KILL", "-x", "lumen"], check=True)
        wait_until("the failure screen", 60, lambda: computer.noted("?log="))
        time.sleep(1)
        (window,) = screen.windows()
        keyboard.press(window, TAB)
        keyboard.press(window, RETURN)
        keyboard.answer(RETURN)
        chosen = Path(tempfile.gettempdir(), f"lumenchosen{os.getpid()}")
        chosen.mkdir()
        try:
            pick_folder(screen, keyboard, chosen)
            keyboard.answer(RETURN)
            is_back(computer)
        finally:
            shutil.rmtree(chosen)
        kept = computer.folder / "data-before-update/newer-data"
        assert (kept / "lumen.db").read_text() == "migrated" and (kept / "broken").exists()
        print("a server that fails for good later: the failure screen goes back, also when nothing can be exported")
    finally:
        computer.kill()


def never_ends(program: Path, folder: Path, keyboard: Keyboard) -> None:
    computer = Computer(folder, program, "does not answer")
    computer.start()
    try:
        keyboard.answer(RETURN)
        keyboard.answer(RETURN)
        for tried in (1, 2, 3):
            wait_until(f"try {tried}", 30, lambda count=tried: computer.state().get("starts_tried") == count)
            computer.kill()
            computer.start()
        wait_until("the update to be undone", 60, lambda: computer.step() == "returned")
        assert computer.state()["starts_tried"] == 3, "the new version was started a fourth time"
        is_back(computer)
        keyboard.answer(RETURN)
        wait_until("the update to be forgotten", 10, lambda: computer.step() == "")
        before = len(computer.started())
        computer.kill()
        computer.start()
        is_back(computer)
        time.sleep(2)
        assert computer.started()[before:] == ["old "], "the update began again"
        assert not questions(keyboard.screen), "the broken version was offered again"
        print("killed in each of 3 first starts: the old version and its data came back and stayed")
    finally:
        computer.kill()


def schema(database: Path) -> int:
    with contextlib.closing(sqlite3.connect(database)) as opened:
        return opened.execute("PRAGMA user_version").fetchone()[0]


def real_database(program: Path, folder: Path, keyboard: Keyboard, lumen: Path) -> None:
    computer = Computer(folder, program, real=str(lumen))
    computer.start()
    try:
        wait_until("a question", 60, lambda: bool(questions(keyboard.screen)))
        wait_until("the web app", 60, lambda: computer.noted("page http"))
        before = schema(computer.data / "lumen.db")
        keyboard.answer(RETURN)
        keyboard.answer(RETURN)
        wait_until("the update to be undone", 60, lambda: computer.step() == "returned")
        wait_until("the old version", 60, lambda: computer.noted("page http"))
        assert computer.image.read_text() == computer.old
        assert "newer Lumen (schema version 999" in (computer.data / "server.previous.log").read_text()
        assert schema(computer.data / "lumen.db") == before
        assert schema(computer.folder / "data-before-update/newer-data/lumen.db") == 999
        print(f"a real database moved to schema 999, which Lumen refuses: schema {before} is back and is served")
    finally:
        computer.kill()


def cut(program: Path, folder: Path, keyboard: Keyboard, after: float, new: str) -> str:
    computer = Computer(folder, program, new)
    (computer.data / "indexes/large").write_bytes(os.urandom(1 << 20) * LARGE_MB)
    computer.start()
    try:
        keyboard.answer(RETURN)
        keyboard.answer(RETURN)
        time.sleep(after)
        step = computer.step() or ("copying" if (folder / "data-before-update.new").exists() else "before")
        computer.kill()
        assert computer.image.read_text() in (computer.old, computer.new), "the program file is damaged"
        computer.start()
        both = [(computer.old, "old"), (computer.new, "migrated")]
        wait_until("a version with its data", 60, lambda: any(computer.serves(*one) for one in both))
        wait_until("an end", 60, lambda: computer.step() in ("", "kept", "returned"))
        wait_until("a version with its data in its place", 10, lambda: any(computer.serves(*one) for one in both))
        assert not Path(f"{computer.image}.new-version").exists(), "the first start left a file"
        if new != "works":
            is_back(computer)
        return f"{step}: {computer.started()[-1].split()[0]} version with its data"
    finally:
        computer.kill()


def cuts(program: Path, keyboard: Keyboard, count: int) -> None:
    for new in ("works", "fails to migrate", "does not start"):
        for number in range(count):
            with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
                after = number / count
                print(f"killed after {after:.2f} s, {new}: {cut(program, Path(folder), keyboard, after, new)}")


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
    parser.add_argument("--lumen", type=Path, help="a built lumen, to go back from a database it refuses")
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
    for new in ("does not start", "fails to migrate", "does not answer"):
        with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
            fails(program, Path(folder), keyboard, new)
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
        fails_later(program, Path(folder), screen, keyboard)
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
        never_ends(program, Path(folder), keyboard)
    if options.lumen:
        with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
            real_database(program, Path(folder), keyboard, options.lumen.resolve())
    cuts(program, keyboard, options.cuts)


if __name__ == "__main__":
    main()
