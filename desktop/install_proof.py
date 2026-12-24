import argparse
import ctypes
import os
import subprocess
import time
import winreg
from collections.abc import Callable
from ctypes import wintypes
from pathlib import Path

from proof import healthy, servers, wait_until

LOCAL = Path(os.environ["LOCALAPPDATA"])
PROGRAM = LOCAL / "Lumen"
DATA = LOCAL / "app.lumen.desktop"
ENTRY = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Lumen"
SHIPPED = (
    "lumen-desktop.exe",
    "lumen.exe",
    "uninstall.exe",
    "vcruntime140.dll",
    "msvcp140.dll",
    "LICENSE",
    "THIRD-PARTY-LICENSES.txt",
    "configs/pipelines",
    "web/dist/index.html",
)
BM_GETCHECK = 0x00F0
BM_CLICK = 0x00F5
WM_SETTEXT = 0x000C
CHECKBOX = "Delete the application data"
user32 = ctypes.windll.user32
Callback = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)


def registered(hive: int, view: int = 0) -> bool:
    try:
        winreg.CloseKey(winreg.OpenKey(hive, ENTRY, 0, winreg.KEY_READ | view))
        return True
    except FileNotFoundError:
        return False


def running(image: str) -> bool:
    command = ["tasklist", "/FI", f"IMAGENAME eq {image}", "/NH"]
    return image.lower() in subprocess.run(command, capture_output=True, text=True).stdout.lower()


def uninstalling() -> bool:
    return any(running(image) for image in ("Au_.exe", "Un_A.exe", "uninstall.exe"))


def install(setup: Path) -> None:
    subprocess.run([setup, "/S"], check=True, timeout=600)
    missing = [name for name in SHIPPED if not (PROGRAM / name).exists()]
    assert not missing, f"not installed: {missing}"
    assert registered(winreg.HKEY_CURRENT_USER), "no entry in the user's list of programs"
    for view in (winreg.KEY_WOW64_32KEY, winreg.KEY_WOW64_64KEY):
        assert not registered(winreg.HKEY_LOCAL_MACHINE, view), "the installer wrote a machine-wide entry"
    for name in ("ProgramFiles", "ProgramFiles(x86)"):
        assert not (Path(os.environ[name]) / "Lumen").exists(), f"files were put in {name}"


def removed(data_kept: bool) -> None:
    wait_until(
        "the uninstaller to finish", 120, lambda: not registered(winreg.HKEY_CURRENT_USER) and not uninstalling()
    )
    wait_until("the server to be gone", 30, lambda: servers() == 0)
    left = [str(path) for path in PROGRAM.rglob("*")] if PROGRAM.exists() else []
    assert not left, f"left behind: {left}"
    marker = DATA / "data" / "kept-by-the-user.txt"
    assert marker.exists() == data_kept, f"data kept is {marker.exists()}, wanted {data_kept}"
    assert DATA.exists() == data_kept, f"the data folder exists is {DATA.exists()}, wanted {data_kept}"


def use() -> subprocess.Popen[bytes]:
    log = DATA / "data" / "desktop.log"
    log.unlink(missing_ok=True)
    app = subprocess.Popen([PROGRAM / "lumen-desktop.exe"])

    def address() -> str:
        lines = log.read_text(encoding="utf-8").splitlines() if log.exists() else []
        return next(
            (line.removeprefix("server listening ") for line in lines if line.startswith("server listening ")), ""
        )

    wait_until("the installed app to start its server", 150, lambda: bool(address()))
    wait_until("a healthy server", 30, lambda: healthy(address()))
    (DATA / "data" / "kept-by-the-user.txt").write_text("mine", encoding="utf-8")
    return app


def close(app: subprocess.Popen[bytes]) -> None:
    subprocess.run(["taskkill", "/PID", str(app.pid)], check=True)
    app.wait(30)
    wait_until("no server after the window was closed", 10, lambda: servers() == 0)
    time.sleep(3)


def text_of(window: int) -> str:
    buffer = ctypes.create_unicode_buffer(256)
    user32.GetWindowTextW(window, buffer, len(buffer))
    return buffer.value


def windows(parent: int | None) -> list[int]:
    found: list[int] = []
    keep = Callback(lambda window, _: found.append(window) or True)
    if parent is None:
        user32.EnumWindows(keep, 0)
    else:
        user32.EnumChildWindows(parent, keep, 0)
    return found


def show_windows() -> None:
    for top in windows(None):
        if not (user32.IsWindowVisible(top) and text_of(top)):
            continue
        print(f"window: {text_of(top)!r}")
        for child in windows(top):
            state = (bool(user32.IsWindowVisible(child)), bool(user32.IsWindowEnabled(child)))
            print(f"  control: {text_of(child)!r} visible, enabled = {state}")


def control(title: str, label: str) -> int:
    def find() -> int:
        for top in windows(None):
            if text_of(top).strip() != title:
                continue
            for child in windows(top):
                if (
                    text_of(child).replace("&", "") == label
                    and user32.IsWindowVisible(child)
                    and user32.IsWindowEnabled(child)
                ):
                    return child
        return 0

    try:
        wait_until(f"'{label}' in '{title}'", 60, lambda: find() != 0)
    except AssertionError:
        show_windows()
        raise
    return find()


def press(window: int) -> None:
    user32.PostMessageW(window, BM_CLICK, 0, 0)


def class_of(window: int) -> str:
    buffer = ctypes.create_unicode_buffer(256)
    user32.GetClassNameW(window, buffer, len(buffer))
    return buffer.value


def choose_folder(folder: Path) -> None:
    title = "Select Folder"
    button = control(title, title)
    (dialog,) = [top for top in windows(None) if text_of(top) == title]
    edits = [child for child in windows(dialog) if class_of(child) == "Edit" and user32.IsWindowVisible(child)]
    user32.SendMessageW(edits[-1], WM_SETTEXT, 0, ctypes.c_wchar_p(str(folder)))
    press(button)
    wait_until("the choice of a folder to close", 30, lambda: not user32.IsWindow(dialog))


def ask(delete: bool) -> None:
    subprocess.Popen([PROGRAM / "uninstall.exe"])
    title = "Lumen Uninstall"
    checkbox = control(title, CHECKBOX)
    assert user32.SendMessageW(checkbox, BM_GETCHECK, 0, 0) == 0, "removing data is ticked without being asked for"
    if delete:
        press(checkbox)
        wait_until("the tick", 10, lambda: user32.SendMessageW(checkbox, BM_GETCHECK, 0, 0) == 1)
    press(control(title, "Uninstall"))
    press(control(title, "Close"))


def size(folder: Path) -> float:
    return sum(path.stat().st_size for path in folder.rglob("*") if path.is_file()) / 1024**2


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("setup", type=Path)
    setup = parser.parse_args().setup.resolve()
    assert not PROGRAM.exists() and not DATA.exists(), "Lumen is already on this computer"
    print(f"installer: {setup.stat().st_size / 1024**2:.1f} MB")

    install(setup)
    print(f"installed: {size(PROGRAM):.1f} MB in {PROGRAM}")
    close(use())

    cases: list[tuple[str, Callable[[], object], bool]] = [
        ("silent removal", lambda: subprocess.run([PROGRAM / "uninstall.exe", "/S"], check=True), True),
        ("asked, box left empty", lambda: ask(delete=False), True),
        ("asked, box ticked", lambda: ask(delete=True), False),
        (
            "silent removal with /DELETEAPPDATA",
            lambda: subprocess.run([PROGRAM / "uninstall.exe", "/S", "/DELETEAPPDATA"], check=True),
            False,
        ),
    ]
    for name, remove, data_kept in cases:
        install(setup)
        close(use())
        remove()
        removed(data_kept)
        print(f"{name}: program gone, data {'kept' if data_kept else 'removed'}")

    install(setup)
    app = use()
    subprocess.run([PROGRAM / "uninstall.exe", "/S"], check=True)
    removed(data_kept=True)
    app.wait(30)
    print("removal while the app runs: window and server stopped, program gone, data kept")
    install(setup)


if __name__ == "__main__":
    main()
