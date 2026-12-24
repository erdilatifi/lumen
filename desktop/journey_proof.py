import argparse
import functools
import hashlib
import http.server
import json
import os
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time
from contextlib import closing
from pathlib import Path
from typing import Any

from proof import WINDOWS, App, servers, wait_until

PORT = 8765
DEVTOOLS = 9333
MAC = sys.platform == "darwin"
WINDOW = "lumen-desktop.exe" if WINDOWS else "lumen-desktop"
GO_BACK_IN_SETTINGS = f"""
const pages = await (await fetch('http://127.0.0.1:{DEVTOOLS}/json')).json()
const socket = new WebSocket(pages.find((page) => page.type === 'page').webSocketDebuggerUrl)
await new Promise((done) => socket.addEventListener('open', done))
const expression = `(async () => {{
  location.hash = '#/settings'
  for (let tries = 0; tries < 120; tries += 1) {{
    const button = [...document.querySelectorAll('button')].find((one) => one.textContent.trim() === 'Go back')
    if (button) {{
      setTimeout(() => button.click(), 500)
      return true
    }}
    await new Promise((done) => setTimeout(done, 500))
  }}
  return false
}})()`
socket.send(JSON.stringify({{ id: 1, method: 'Runtime.evaluate', params: {{ expression, awaitPromise: true }} }}))
const answer = await new Promise((done) => socket.addEventListener('message', (message) => done(message.data)))
if (JSON.parse(answer).result.result.value !== true) throw new Error(answer)
socket.close()
"""

Facts = dict[str, list[tuple[Any, ...]]]


def facts(data: Path) -> Facts:
    questions = {
        "collections": "SELECT id, name FROM collections ORDER BY id",
        "documents": "SELECT id, uri, text FROM documents ORDER BY id",
        "jobs": "SELECT id, status FROM jobs ORDER BY id",
    }
    with closing(sqlite3.connect(data / "lumen.db", timeout=30)) as database:
        return {name: database.execute(question).fetchall() for name, question in questions.items()}


def digest(file: Path) -> str:
    return hashlib.sha256(file.read_bytes()).hexdigest()


def publish(package: Path, version: str, kind: str, key: Path, folder: Path) -> None:
    shutil.copy(package, folder)
    entry = {
        "platform": f"{'windows' if WINDOWS else 'linux'}-x86_64",
        "kind": kind,
        "name": package.name,
        "url": f"http://127.0.0.1:{PORT}/{package.name}",
        "sha256": digest(package),
        "size": package.stat().st_size,
    }
    manifest = folder / "latest.json"
    manifest.write_text(
        json.dumps({"version": version, "channel": "stable", "notes": "The next version.", "files": [entry]})
    )
    sign = ["openssl", "pkeyutl", "-sign", "-rawin", "-inkey", key, "-in", manifest, "-out", folder / "latest.json.sig"]
    subprocess.run(sign, check=True)
    handler = functools.partial(http.server.SimpleHTTPRequestHandler, directory=str(folder))
    server = http.server.ThreadingHTTPServer(("127.0.0.1", PORT), handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()


class Journey:
    def __init__(self, folder: Path, data: Path, documents: bool) -> None:
        self.folder = folder
        self.data = data
        self.documents = documents
        self.chosen = folder / "chosen"
        self.chosen.mkdir()
        self.added = 0
        self.app: App | None = None

    def start(self, program: Path, **environment: str) -> None:
        (self.data / "desktop.log").unlink(missing_ok=True)
        self.app = App(program, self.data, **environment)
        self.served()

    def noted(self, line: str) -> bool:
        log = self.data / "desktop.log"
        return log.exists() and line in log.read_text(encoding="utf-8")

    def served(self) -> None:
        wait_until("the web app in the window", 240, lambda: self.noted("page http"))

    def add(self) -> Facts:
        assert self.app
        self.added += 1
        note = self.folder / f"note {self.added}.md"
        note.write_text(f"# Note {self.added}\n\nThe house has {self.added} rooms.\n", encoding="utf-8")
        subprocess.run([self.app.program, note], env=self.app.environment, timeout=60, check=True)

        def finished() -> bool:
            jobs = facts(self.data)["jobs"]
            return len(jobs) == self.added and all(status in ("done", "failed") for _, status in jobs)

        wait_until(f"the import of note {self.added}", 300, finished)
        found = facts(self.data)
        if self.documents:
            assert len(found["documents"]) == self.added, found
        return found

    def state(self) -> dict[str, Any]:
        try:
            return json.loads((self.data.with_name(f"{self.data.name}-before-update") / "state.json").read_text())
        except (OSError, ValueError):
            return {}

    def newer_data(self) -> Path:
        return self.data.with_name(f"{self.data.name}-before-update") / "newer-data"

    def exported(self) -> Path:
        (export,) = self.chosen.iterdir()
        return export

    def quit(self) -> None:
        if WINDOWS:
            subprocess.run(["taskkill", "/F", "/IM", WINDOW], capture_output=True)
        else:
            subprocess.run(["pkill", "-KILL", "-x", WINDOW])
        if self.app:
            self.app.process.wait()
        wait_until("no server after Lumen ended", 30, lambda: servers() == 0)


def with_the_updater(journey: Journey, desk: Any, old: str, new: str) -> None:
    desk.install()
    assert desk.version() == old, desk.version()
    journey.start(desk.program, **desk.environment)
    before = journey.add()
    print(f"installed {old} and added a document")

    desk.answer("Install")
    desk.answer("Install")
    wait_until("the new version to be kept", 600, lambda: journey.state().get("step") == "kept")
    wait_until("the new version in its place", 30, lambda: desk.version() == new)
    journey.served()
    assert facts(journey.data) == before, "the update changed the data"
    desk.nothing_is_left()
    later = journey.add()
    print(f"updated to {new}: the data is the same, and a second document was added")

    desk.go_back(journey)
    wait_until("the old version to return", 300, lambda: journey.state().get("step") == "returned")
    journey.served()
    assert desk.version() == old, desk.version()
    assert facts(journey.data) == before, "going back did not bring the old data back"
    assert facts(journey.exported()) == later, "the later work was not exported"
    assert facts(journey.newer_data()) == later, "the later work was not kept"
    desk.answer("OK")
    wait_until("the update to be forgotten", 30, lambda: not journey.state())
    journey.quit()
    print(f"went back to {old}: the old data is back, the later work is exported and kept")


def by_hand(journey: Journey, desk: Any, old: str, new: str) -> None:
    desk.install("old")
    assert desk.version() == old, desk.version()
    journey.start(desk.program)
    before = journey.add()
    journey.quit()
    print(f"installed {old} and added a document")

    saved = journey.chosen / "backup"
    desk.lumen("backup", saved, data=journey.data)
    desk.install("new")
    assert desk.version() == new, desk.version()
    journey.start(desk.program)
    assert facts(journey.data) == before, "the update changed the data"
    later = journey.add()
    journey.quit()
    print(f"replaced it by {new}: the data is the same, and a second document was added")

    newer = journey.data.rename(journey.folder / "newer")
    desk.install("old")
    desk.lumen("restore", saved, data=journey.data)
    assert desk.version() == old, desk.version()
    journey.start(desk.program)
    assert facts(journey.data) == before, "the backup did not bring the old data back"
    assert facts(newer) == later
    journey.quit()
    print(f"went back to {old} with the backup: the old data is back")


class Appimage:
    def __init__(self, old: Path, folder: Path, versions: dict[str, str]) -> None:
        from tray_proof import Screen
        from update_proof import Keyboard

        self.old = old
        self.environment: dict[str, str] = {}
        self.program = folder / "Lumen.AppImage"
        self.versions = versions
        self.screen = Screen()
        self.keyboard = Keyboard(self.screen)

    def install(self) -> None:
        shutil.copy(self.old, self.program)
        self.program.chmod(0o755)

    def version(self) -> str:
        return self.versions.get(digest(self.program), "unknown")

    def answer(self, _: str) -> None:
        from update_proof import RETURN

        self.keyboard.answer(RETURN)

    def nothing_is_left(self) -> None:
        assert not self.program.with_name(f"{self.program.name}.new-version").exists()

    def go_back(self, journey: Journey) -> None:
        from update_proof import RETURN, TAB, pick_folder

        def failed() -> bool:
            subprocess.run(["pkill", "-KILL", "-x", "lumen"])
            time.sleep(0.5)
            return journey.noted("?log=")

        wait_until("the failure screen", 120, failed)
        time.sleep(2)
        (window,) = self.screen.windows()
        self.keyboard.press(window, TAB)
        self.keyboard.press(window, RETURN)
        self.answer("Choose a folder")
        pick_folder(self.screen, self.keyboard, journey.chosen)
        self.answer("Go back")


class Installer:
    def __init__(self, old: Path) -> None:
        import install_proof

        self.old = old
        arguments = f"--remote-debugging-port={DEVTOOLS} --remote-allow-origins=*"
        self.environment = {"WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS": arguments}
        self.proof = install_proof
        self.program = install_proof.PROGRAM / WINDOW

    def install(self) -> None:
        self.proof.install(self.old)

    def version(self) -> str:
        return version_of(self.program.with_name("lumen.exe"))

    def answer(self, label: str) -> None:
        button = self.proof.control("Lumen", label)
        self.proof.press(button)
        wait_until("the question to close", 30, lambda: not self.proof.user32.IsWindow(button))

    def nothing_is_left(self) -> None:
        key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\RunOnce"
        entry = subprocess.run(["reg", "query", key, "/v", "LumenUpdate"], capture_output=True)
        assert entry.returncode != 0, "the entry for the next sign-in was left behind"

    def go_back(self, journey: Journey) -> None:
        subprocess.run(["node", "--input-type=module", "-e", GO_BACK_IN_SETTINGS], check=True, timeout=120)
        self.answer("Choose a folder")
        self.proof.choose_folder(journey.chosen)
        self.answer("Go back")


class ByHand:
    def __init__(self, packages: dict[str, Path], folder: Path) -> None:
        self.packages = packages
        self.app = folder / "Lumen.app"
        self.program = self.app / "Contents/MacOS" / WINDOW if MAC else Path("/usr/bin", WINDOW)

    def install(self, which: str) -> None:
        if MAC:
            shutil.rmtree(self.app, ignore_errors=True)
            shutil.copytree(self.packages[which], self.app, symlinks=True)
        else:
            command = ["dpkg", "--install", str(self.packages[which])]
            subprocess.run(command if os.geteuid() == 0 else ["sudo", *command], check=True)

    def version(self) -> str:
        return version_of(self.program.with_name("lumen"))

    def lumen(self, command: str, folder: Path, data: Path) -> None:
        environment = {**os.environ, "LUMEN_DATA_DIR": str(data)}
        subprocess.run([self.program.with_name("lumen"), command, folder], env=environment, check=True)


def version_of(lumen: Path) -> str:
    return subprocess.run([lumen, "--version"], capture_output=True, text=True, check=True).stdout.split()[-1]


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("old", type=Path)
    parser.add_argument("new", type=Path)
    parser.add_argument("--versions", nargs=2, required=True)
    parser.add_argument("--key", type=Path, help="the test key the packages were built for")
    parser.add_argument("--without-models", action="store_true", help="do not ask for indexed documents")
    options = parser.parse_args()
    old, new = options.old.resolve(), options.new.resolve()
    before, after = options.versions
    assert servers() == 0, "a lumen process already runs on this computer"
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as created:
        folder = Path(created).resolve()
        if WINDOWS:
            import install_proof

            data = install_proof.DATA / "data"
            assert not data.exists(), "Lumen is already on this computer"
        else:
            data = folder / "data"
        journey = Journey(folder, data, not options.without_models)
        try:
            if options.key:
                packages = folder / "packages"
                packages.mkdir()
                publish(new, after, "nsis" if WINDOWS else "appimage", options.key.resolve(), packages)
                versions = {digest(old): before, digest(new): after}
                desk = Installer(old) if WINDOWS else Appimage(old, folder, versions)
                with_the_updater(journey, desk, before, after)
            else:
                by_hand(journey, ByHand({"old": old, "new": new}, folder), before, after)
        except BaseException:
            before_update = data.with_name(f"{data.name}-before-update")
            for log in [*data.glob("*.log"), *before_update.glob("*.log"), before_update / "state.json"]:
                if log.exists():
                    print(f"--- {log}\n{log.read_text(encoding='utf-8', errors='replace')[-4000:]}", file=sys.stderr)
            raise
        finally:
            journey.quit()


if __name__ == "__main__":
    main()
