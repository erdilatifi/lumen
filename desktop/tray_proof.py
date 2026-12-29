import argparse
import ctypes
import os
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

from gi.repository import Gio, GLib
from proof import App, servers, wait_until

WATCHER = "org.kde.StatusNotifierWatcher"
WATCHER_PATH = "/StatusNotifierWatcher"
WATCHER_XML = f"""<node><interface name="{WATCHER}">
<method name="RegisterStatusNotifierItem"><arg type="s" direction="in"/></method>
<property name="IsStatusNotifierHostRegistered" type="b" access="read"/>
<property name="RegisteredStatusNotifierItems" type="as" access="read"/>
<property name="ProtocolVersion" type="i" access="read"/>
<signal name="StatusNotifierHostRegistered"/>
<signal name="StatusNotifierHostUnregistered"/>
</interface></node>"""
NOTICES = "org.freedesktop.Notifications"
NOTICES_PATH = "/org/freedesktop/Notifications"
NOTICES_XML = f"""<node><interface name="{NOTICES}"><method name="Notify">
{"".join(f'<arg type="{kind}" direction="in"/>' for kind in ("s", "u", "s", "s", "s", "as", "a{sv}", "i"))}
<arg type="u" direction="out"/></method></interface></node>"""
KEEP_RUNNING = "Keep running when the window is closed"
MISSING_LIBRARIES = [
    f"lib{name}3.so{version}" for name in ("ayatana-appindicator", "appindicator") for version in ("", ".1")
]


class Tray:
    def __init__(self) -> None:
        self.bus = Gio.bus_get_sync(Gio.BusType.SESSION)
        self.host = False
        self.answers = 0
        self.items: list[tuple[str, str]] = []
        interface = Gio.DBusNodeInfo.new_for_xml(WATCHER_XML).interfaces[0]
        self.bus.register_object(WATCHER_PATH, interface, self.registered, self.read, None)
        self.ask_bus("RequestName", GLib.Variant("(su)", (WATCHER, 4)))
        self.notices: list[tuple[str, tuple]] = []
        interface = Gio.DBusNodeInfo.new_for_xml(NOTICES_XML).interfaces[0]
        self.bus.register_object(NOTICES_PATH, interface, self.notified, None, None)
        self.ask_bus("RequestName", GLib.Variant("(su)", (NOTICES, 4)))
        threading.Thread(target=GLib.MainLoop().run, daemon=True).start()

    def ask_bus(self, method: str, parameters: GLib.Variant):
        bus = "org.freedesktop.DBus"
        answer = self.bus.call_sync(
            bus, "/org/freedesktop/DBus", bus, method, parameters, None, Gio.DBusCallFlags.NONE, 5000, None
        )
        return answer.unpack()[0]

    def notified(self, _bus, sender, _path, _interface, _method, parameters, invocation) -> None:
        self.notices.append((sender, parameters.unpack()))
        invocation.return_value(GLib.Variant("(u)", (len(self.notices),)))

    def registered(self, _bus, sender, _path, _interface, _method, parameters, invocation) -> None:
        self.items.append((sender, parameters.unpack()[0]))
        invocation.return_value(None)

    def read(self, _bus, _sender, _path, _interface, name) -> GLib.Variant:
        if name == "IsStatusNotifierHostRegistered":
            GLib.idle_add(self.answered)
            return GLib.Variant("b", self.host)
        return GLib.Variant("as", []) if name == "RegisteredStatusNotifierItems" else GLib.Variant("i", 0)

    def answered(self) -> bool:
        self.answers += 1
        return GLib.SOURCE_REMOVE

    def show(self, host: bool) -> None:
        self.host = host
        signal = "StatusNotifierHostRegistered" if host else "StatusNotifierHostUnregistered"
        self.bus.emit_signal(None, WATCHER_PATH, WATCHER, signal, None)

    def call(self, path: str, interface: str, method: str, parameters: GLib.Variant):
        name = self.items[-1][0]
        answer = self.bus.call_sync(name, path, interface, method, parameters, None, Gio.DBusCallFlags.NONE, 5000, None)
        return answer.unpack()

    def show_and_let_lumen_notice(self) -> None:
        before = self.answers
        self.show(True)
        wait_until("Lumen to ask for the host", 10, lambda: self.answers > before)
        self.entries()

    def entries(self) -> tuple[str, dict[str, int]]:
        question = GLib.Variant("(ss)", ("org.kde.StatusNotifierItem", "Menu"))
        (menu,) = self.call(self.items[-1][1], "org.freedesktop.DBus.Properties", "Get", question)
        layout = GLib.Variant("(iias)", (0, -1, []))
        _, (_, _, entries) = self.call(menu, "com.canonical.dbusmenu", "GetLayout", layout)
        return menu, {properties.get("label", "").replace("_", ""): number for number, properties, _ in entries}

    def click(self, label: str) -> None:
        wait_until("the tray icon", 30, lambda: bool(self.items))
        menu, found = self.entries()
        event = GLib.Variant("(isvu)", (found[label], "clicked", GLib.Variant("i", 0), 0))
        self.call(menu, "com.canonical.dbusmenu", "Event", event)


class Attributes(ctypes.Structure):
    _fields_ = [
        ("before", ctypes.c_int * 5),
        ("visual", ctypes.c_void_p),
        ("root", ctypes.c_ulong),
        ("kind", ctypes.c_int * 4),
        ("planes", ctypes.c_ulong * 2),
        ("save_under", ctypes.c_int),
        ("colormap", ctypes.c_ulong),
        ("map_installed", ctypes.c_int),
        ("map_state", ctypes.c_int),
        ("after", ctypes.c_long * 8),
    ]


class Message(ctypes.Structure):
    _fields_ = [
        ("type", ctypes.c_int),
        ("serial", ctypes.c_ulong),
        ("send_event", ctypes.c_int),
        ("display", ctypes.c_void_p),
        ("window", ctypes.c_ulong),
        ("message_type", ctypes.c_ulong),
        ("format", ctypes.c_int),
        ("data", ctypes.c_long * 5),
        ("after", ctypes.c_long * 16),
    ]


class Screen:
    def __init__(self) -> None:
        self.x = ctypes.CDLL("libX11.so.6")
        self.x.XOpenDisplay.restype = ctypes.c_void_p
        self.x.XDefaultRootWindow.restype = ctypes.c_ulong
        self.x.XInternAtom.restype = ctypes.c_ulong
        self.display = ctypes.c_void_p(self.x.XOpenDisplay(None))
        self.handler = ctypes.CFUNCTYPE(ctypes.c_int, ctypes.c_void_p, ctypes.c_void_p)(lambda *_: 0)
        self.x.XSetErrorHandler(self.handler)

    def windows(self, title: bytes = b"Lumen") -> list[int]:
        root, parent = ctypes.c_ulong(), ctypes.c_ulong()
        children, count = ctypes.POINTER(ctypes.c_ulong)(), ctypes.c_uint()
        top = ctypes.c_ulong(self.x.XDefaultRootWindow(self.display))
        found = (ctypes.byref(part) for part in (root, parent, children, count))
        self.x.XQueryTree(self.display, top, *found)
        return [window for window in children[: count.value] if self.shows(ctypes.c_ulong(window), title)]

    def shows(self, window: ctypes.c_ulong, title: bytes) -> bool:
        name, attributes = ctypes.c_char_p(), Attributes()
        self.x.XFetchName(self.display, window, ctypes.byref(name))
        self.x.XGetWindowAttributes(self.display, window, ctypes.byref(attributes))
        return name.value == title and attributes.map_state == 2

    def close_window(self) -> None:
        (window,) = self.windows()
        protocols = self.x.XInternAtom(self.display, b"WM_PROTOCOLS", 0)
        delete = self.x.XInternAtom(self.display, b"WM_DELETE_WINDOW", 0)
        message = Message(33, 0, 1, self.display, window, protocols, 32, (delete, 0, 0, 0, 0))
        self.x.XSendEvent(self.display, ctypes.c_ulong(window), 0, ctypes.c_long(0), ctypes.byref(message))
        self.x.XSync(self.display, 0)


def hidden(screen: Screen, app: App) -> None:
    wait_until("the window to hide", 10, lambda: not screen.windows())
    wait_until("one server", 5, lambda: servers() == 1)
    assert app.process.poll() is None, "Lumen ended instead of staying in the tray"


def visible(screen: Screen, why: str) -> None:
    wait_until(f"the window {why}", 10, lambda: len(screen.windows()) == 1)


def ended(app: App, why: str) -> None:
    wait_until(f"Lumen to end after {why}", 20, lambda: app.process.poll() is not None)
    wait_until("no server", 5, lambda: servers() == 0)


def stays_in_the_tray(program: Path, data: Path, tray: Tray, screen: Screen) -> None:
    tray.show(True)
    app = App(program, data)
    try:
        app.wait_for("page http", 1)
        settings = data / "desktop-settings"
        tray.click(KEEP_RUNNING)
        wait_until("the choice on disk", 10, lambda: settings.exists() and "keep-running=true" in settings.read_text())
        screen.close_window()
        hidden(screen, app)
        tray.show(False)
        visible(screen, "back when the tray is gone")
        subprocess.run([program], env=app.environment, check=True, timeout=30)
        tray.show_and_let_lumen_notice()
        assert len(screen.windows()) == 1, "a window in use was hidden when the tray returned"
        screen.close_window()
        hidden(screen, app)
        subprocess.run([program, "--background"], env=app.environment, check=True, timeout=30)
        time.sleep(2)
        hidden(screen, app)
        subprocess.run([program], env=app.environment, check=True, timeout=30)
        visible(screen, "brought back by a second start")
        screen.close_window()
        hidden(screen, app)
        tray.click("Open Lumen")
        visible(screen, "opened from the tray")
        screen.close_window()
        hidden(screen, app)
        tray.click("Quit Lumen")
        ended(app, "quitting from the tray")
        print("tray: closing hides, a lost tray or a second start brings the window back, open and quit work")
    finally:
        app.end()


def hold_a_tray() -> None:
    Tray().show(True)
    print("ready", flush=True)
    sys.stdin.read()


def killed_tray(program: Path, data: Path, screen: Screen) -> None:
    command = [sys.executable, "-c", "import tray_proof; tray_proof.hold_a_tray()"]
    here = Path(__file__).resolve().parent
    pipe = subprocess.PIPE
    with subprocess.Popen(command, cwd=here, stdin=pipe, stdout=pipe) as holder:
        assert holder.stdout.readline() == b"ready\n"
        (data / "desktop-settings").write_text("keep-running=true\n")
        app = App(program, data, "--background")
        try:
            app.wait_for("page http", 1)
            hidden(screen, app)
            holder.kill()
            visible(screen, "back after the tray was killed")
            screen.close_window()
            ended(app, "closing the only way in")
            print("killed tray: the hidden window comes back and closing ends Lumen")
        finally:
            holder.kill()
            app.end()


def closing_ends(program: Path, data: Path, screen: Screen, **environment: str) -> App:
    (data / "desktop-settings").write_text("keep-running=true\n")
    app = App(program, data, "--background", **environment)
    try:
        app.wait_for("page http", 1)
        visible(screen, "in reach although it started in the background")
        screen.close_window()
        ended(app, "closing the only way in")
        return app
    finally:
        app.end()


def without_a_host(program: Path, data: Path, tray: Tray, screen: Screen) -> None:
    tray.show(False)
    closing_ends(program, data, screen)
    print("no tray host: the window stays in reach and closing ends Lumen")


def without_the_library(program: Path, data: Path, tray: Tray, screen: Screen) -> None:
    tray.show(True)
    broken = data / "libraries"
    broken.mkdir()
    for name in MISSING_LIBRARIES:
        (broken / name).write_text("not a library")
    path = f"{broken}:{os.environ.get('LD_LIBRARY_PATH', '')}"
    app = closing_ends(program, data, screen, LD_LIBRARY_PATH=path)
    assert app.noted("no tray icon: "), "the missing library was not noted"
    print("no tray library: Lumen starts without an icon and closing ends it")


def without_known_images(program: Path, data: Path, tray: Tray, screen: Screen) -> None:
    tray.show(False)
    shared = data / "shared"
    shared.mkdir()
    (shared / "glib-2.0").symlink_to("/usr/share/glib-2.0")
    app = closing_ends(program, data, screen, XDG_DATA_DIRS=str(shared), XDG_DATA_HOME=str(data / "home"))
    assert app.noted("no tray icon: "), "the unknown images were not noted"
    print("no image types on the system: Lumen starts without an icon and closing ends it")


def starts_hidden(program: Path, data: Path, tray: Tray, screen: Screen) -> None:
    tray.show(True)
    app = App(program, data, "--background")
    try:
        app.wait_for("page http", 1)
        hidden(screen, app)
        print("background: it starts hidden while the tray shows its icon")
    finally:
        app.end()


def tells_that_it_stopped(program: Path, data: Path, tray: Tray, screen: Screen) -> None:
    tray.show(True)
    app = App(program, data, "--background")
    try:
        for start in (1, 2, 3, 4):
            app.wait_for("server listening ", start)
            app.kill_server()
        app.wait_for("gave up", 1)
        wait_until("the notification", 10, lambda: bool(tray.notices))
        ((sender, (name, _, icon, title, words, *_)),) = tray.notices
        assert (name, icon, title) == ("Lumen", "lumen-desktop", "Lumen"), (name, icon, title)
        assert words.startswith("Lumen stopped working."), words
        time.sleep(1)
        assert tray.ask_bus("NameHasOwner", GLib.Variant("(s)", (sender,))), "the sender left, which removes the notice"
        print("notification: a hidden Lumen tells under its own name that it stopped")
    finally:
        app.end()


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("program", type=Path)
    program = parser.parse_args().program.resolve()
    assert servers() == 0, "a lumen process already runs on this computer"
    screen = Screen()
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as data:
        killed_tray(program, Path(data), screen)
    tray = Tray()
    scenarios = (
        stays_in_the_tray,
        starts_hidden,
        tells_that_it_stopped,
        without_a_host,
        without_the_library,
        without_known_images,
    )
    for scenario in scenarios:
        with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as data:
            scenario(program, Path(data), tray, screen)


if __name__ == "__main__":
    main()
