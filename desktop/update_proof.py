import argparse
import ctypes
import hashlib
import shutil
import sys
import tempfile
from collections.abc import Callable
from pathlib import Path

from proof import App, servers, wait_until
from tray_proof import KEEP_RUNNING, Attributes, Screen, Tray, ended, hidden

NEXT = "9.0.0"
LUMEN = """import hashlib, http.server, json, os, pathlib, sys, threading

data = pathlib.Path(os.environ["LUMEN_DATA_DIR"])
if sys.argv[1] == "update":
    with (data / "asked").open("a") as asked:
        asked.write(" ".join(sys.argv[2:]) + "\\n")
    if "--check" in sys.argv:
        offer = {"state": "available", "version": "9.0.0", "notes": "n", "security": False, "postponed": False}
        print(json.dumps(offer))
    elif "--download" in sys.argv:
        package = data / "Lumen_9.0.0.AppImage"
        digest = hashlib.sha256(package.read_bytes()).hexdigest()
        print(json.dumps({"state": "ready", "version": "9.0.0", "path": str(package), "sha256": digest}))
    sys.exit()


class Page(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.send_header("content-type", "text/html")
        self.send_header("content-length", "2")
        self.end_headers()
        self.wfile.write(b"ok")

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


class Keyboard:
    def __init__(self, screen: Screen) -> None:
        self.screen = screen
        self.test = ctypes.CDLL("libXtst.so.6")

    def press(self, window: int, *symbols: int) -> None:
        x, display = self.screen.x, self.screen.display
        x.XSetInputFocus(display, ctypes.c_ulong(window), 1, ctypes.c_ulong(0))
        for symbol in symbols:
            key = x.XKeysymToKeycode(display, ctypes.c_ulong(symbol))
            for down in (1, 0):
                self.test.XTestFakeKeyEvent(display, key, down, ctypes.c_ulong(0))
        x.XSync(display, 0)


def installed(folder: Path, program: Path) -> tuple[Path, dict[str, str]]:
    mounted = folder / "mounted"
    programs = mounted / "usr/bin"
    programs.mkdir(parents=True)
    (mounted / "usr/lib/Lumen").mkdir(parents=True)
    window = Path(shutil.copy(program, programs))
    lumen = programs / "lumen"
    lumen.write_text(f"#!{sys.executable} -I\n{LUMEN}", encoding="utf-8")
    lumen.chmod(0o755)
    image = folder / "Lumen.AppImage"
    image.write_text("old", encoding="utf-8")
    return window, {"APPDIR": str(mounted), "APPIMAGE": str(image)}


def width(screen: Screen, window: int) -> int:
    attributes = Attributes()
    screen.x.XGetWindowAttributes(screen.display, ctypes.c_ulong(window), ctypes.byref(attributes))
    return attributes.before[2]


def questions(screen: Screen) -> list[int]:
    return [window for window in screen.windows() if width(screen, window) < NARROWER_THAN_LUMEN]


def dialog(screen: Screen) -> int:
    wait_until("a question of the updater", 30, lambda: bool(questions(screen)))
    return questions(screen)[0]


def answered(screen: Screen, window: int) -> None:
    wait_until("the question to close", 10, lambda: window not in screen.windows())


def updates_while_hidden(program: Path, folder: Path, screen: Screen, install: Callable[[int], None]) -> None:
    data = folder / "data"
    data.mkdir()
    (data / "desktop-settings").write_text("keep-running=true\n")
    restarted = folder / "restarted"
    package = data / f"Lumen_{NEXT}.AppImage"
    package.write_text(f'#!/bin/sh\necho "$@" > {restarted}\n', encoding="utf-8")
    wanted = hashlib.sha256(package.read_bytes()).hexdigest()
    window, environment = installed(folder, program)
    image = Path(environment["APPIMAGE"])
    opened = data / "opened.md"
    opened.write_text("# Opened\n", encoding="utf-8")
    app = App(window, data, "--background", str(opened), **environment)
    try:
        app.wait_for("page http", 1)
        for _ in ("the offer", "the last question"):
            question = dialog(screen)
            assert len(screen.windows()) == 1, "the updater brought the hidden window back"
            install(question)
            answered(screen, question)
        wait_until("the new program to start", 30, restarted.exists)
        assert hashlib.sha256(image.read_bytes()).hexdigest() == wanted, "the program was not replaced"
        assert restarted.read_text().split() == [], "the new program would hide or add the opened file again"
        ended(app, "the update")
        asked = (data / "asked").read_text().splitlines()
        assert asked == ["--json --check", "--json --download --kind appimage"], asked
        print("update: a window hidden in the tray offers it, installs it and starts the new program")
    finally:
        app.end()


def the_tray_still_works(
    program: Path, folder: Path, tray: Tray, screen: Screen, dismiss: Callable[[int], None]
) -> None:
    data = folder / "data"
    window, environment = installed(folder, program)
    app = App(window, data, **environment)
    try:
        app.wait_for("page http", 1)
        wait_until("the window behind the question", 30, lambda: len(screen.windows()) == 2)
        question = dialog(screen)
        dismiss(question)
        answered(screen, question)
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
    program = parser.parse_args().program.resolve()
    assert servers() == 0, "a lumen process already runs on this computer"
    screen = Screen()
    keyboard = Keyboard(screen)
    tray = Tray()
    tray.show(True)
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
        updates_while_hidden(program, Path(folder), screen, lambda window: keyboard.press(window, RETURN))
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
        the_tray_still_works(program, Path(folder), tray, screen, lambda window: keyboard.press(window, ESCAPE))


if __name__ == "__main__":
    main()
