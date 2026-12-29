import argparse
import contextlib
import json
import os
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import time
import traceback
import urllib.request
from collections.abc import Callable
from pathlib import Path
from typing import Any

from proof import FORCE, WINDOWS, App, healthy, servers, wait_until
from update_server import Updates

PIPELINE = "name: default\nembedder: hash-256\nrerank:\n  model: lexical\nverify:\n  model: lexical\n"
OWN_SETTINGS = ("LUMEN_LLM_PROVIDER", "LUMEN_PIPELINE", "LUMEN_BACKUP_DIR")


def desktop_for(folder: Path, package: Path) -> Any:
    if package.suffix == ".exe":
        from journey_windows import WindowsDesktop

        return WindowsDesktop(folder, package)
    if package.suffix == ".AppImage":
        from journey_linux import LinuxDesktop

        return LinuxDesktop(folder, package)
    from journey_by_hand import HandInstalled

    return HandInstalled(folder, package)


class Computer:
    def __init__(self, folder: Path, old: Path, new: Path, versions: tuple[str, str], seed: str) -> None:
        self.folder = folder
        self.old = old
        self.new = new
        self.old_version, self.new_version = versions
        self.data = folder / "data"
        self.data.mkdir()
        (folder / "configs/pipelines").mkdir(parents=True)
        (folder / "configs/pipelines/default.yaml").write_text(PIPELINE)
        (folder / "notes").mkdir()
        (folder / "served").mkdir()
        for name in OWN_SETTINGS:
            os.environ.pop(name, None)
        os.environ.update(
            LUMEN_DATA_DIR=str(self.data),
            LUMEN_CONFIGS_DIR=str(folder / "configs"),
            LUMEN_MODELS_DIR=str(folder / "models"),
            LUMEN_PROFILE="lite",
            LUMEN_NO_LLM="true",
            LUMEN_RATE_PER_MINUTE="100000",
        )
        self.desktop = desktop_for(folder, old)
        self.updates = Updates(folder / "served", seed, self.desktop.platform, self.desktop.kind)
        self.app: App | None = None
        self.key = self.desktop.lumen("key", "create", "journey", "--groups", "*").strip()
        self.collection = ""

    def start(self, version: str = "") -> None:
        self.app = App(self.desktop.program, self.data)
        self.serves(version or self.old_version)

    def stop(self) -> None:
        self.desktop.kill()
        wait_until("no server after Lumen was stopped", 30, lambda: servers() == 0)
        (self.data / "update.json").unlink(missing_ok=True)

    def noted(self, start: str) -> list[str]:
        assert self.app, "Lumen was not started"
        with contextlib.suppress(OSError):
            return self.app.noted(start)
        return []

    def address(self) -> str:
        return (self.noted("server listening ") or [""])[-1]

    def serves(self, version: str) -> None:
        def works() -> bool:
            address = self.address()
            if not address or not healthy(address) or self.address() != address:
                return False
            return f"{address}/" in self.noted("page ") and self.desktop.version() == version

        wait_until(f"Lumen {version} in its window", 240, works)

    def state(self) -> dict[str, Any]:
        with contextlib.suppress(OSError, ValueError):
            return json.loads((self.folder / "data-before-update/state.json").read_text(encoding="utf-8"))
        return {}

    def step(self) -> str:
        return self.state().get("step", "")

    def call(self, path: str, body: dict[str, Any] | None = None) -> Any:
        request = urllib.request.Request(
            f"{self.address()}/v1/{path}",
            None if body is None else json.dumps(body).encode(),
            {"authorization": f"Bearer {self.key}", "content-type": "application/json"},
        )
        with urllib.request.urlopen(request, timeout=60) as answer:
            return json.load(answer)

    def work(self, name: str) -> None:
        if not self.collection:
            self.collection = self.call("collections", {"name": "journey"})["id"]
        project = self.call("projects", {"name": f"project {name}"})["id"]
        self.call("conversations", {"title": f"conversation {name}", "project_id": project})
        note = self.folder / f"notes/{name}.md"
        note.write_text(f"# {name}\n\nThe word of this note is {word(name)}.\n", encoding="utf-8")
        job = self.call(f"collections/{self.collection}/ingest", {"source": str(note)})["id"]
        wait_until(
            f"{name} to be read",
            60,
            lambda: self.call(f"jobs/{job}")["status"] in ("succeeded", "failed"),
        )
        assert self.finds(name), f"{name} was read but cannot be found: {self.call(f'jobs/{job}')}"

    def finds(self, name: str) -> bool:
        found = self.call("retrieve", {"collection": self.collection, "query": word(name), "k": 3})
        return word(name) in json.dumps(found["hits"])

    def everything(self) -> dict[str, Any]:
        documents = self.call(f"collections/{self.collection}/documents")
        return {
            "projects": by_id(self.call("projects")),
            "conversations": by_id(self.call("conversations?limit=1000")),
            "documents": by_id(documents),
            "texts": {document["id"]: self.call(f"documents/{document['id']}")["text"] for document in documents},
        }

    def unchanged(self, before: dict[str, Any], names: list[str], when: str) -> None:
        after = self.everything()
        for kind, held in before.items():
            assert after[kind] == held, f"{kind} {when}: {after[kind]}\nbefore: {held}"
        lost = [name for name in names if not self.finds(name)]
        assert not lost, f"not found {when}: {lost}"

    def update(self) -> None:
        self.desktop.take_offer()
        self.desktop.agree()

    def start_during_the_trial(self) -> None:
        wait_until("the first start of the new version", 240, lambda: self.step() == "trying")
        assert self.app, "Lumen was not started"
        subprocess.run([self.desktop.program], env=self.app.environment, timeout=60)
        assert self.step() in ("trying", "kept"), f"a second start ended the trial: {self.state()}"

    def forget_the_return(self) -> None:
        self.desktop.agree()
        wait_until("the return to be forgotten", 30, lambda: self.step() == "")

    def kill_new_servers(self) -> None:
        killed = ""
        started = time.monotonic()
        while self.step() not in ("returning", "returned"):
            assert time.monotonic() - started < 600, "the new version was not given up"
            server = (self.noted("server started pid=") or [""])[-1]
            if self.step() == "trying" and server.isdigit() and server != killed:
                with contextlib.suppress(OSError):
                    os.kill(int(server), FORCE)
                killed = server
            time.sleep(0.02)

    def kill_new_program(self) -> None:
        started = time.monotonic()
        while self.step() not in ("returning", "returned"):
            assert time.monotonic() - started < 600, "the new version was not given up"
            if self.step() == "trying":
                self.desktop.kill_first_start()
            time.sleep(0.02)


def word(name: str) -> str:
    return "zebra" + "".join(chr(ord("a") + int(letter)) if letter.isdigit() else letter for letter in name)


def by_id(entries: list[dict[str, Any]]) -> dict[str, dict[str, Any]]:
    return {entry["id"]: entry for entry in entries}


def titles(database: Path) -> set[str]:
    with contextlib.closing(sqlite3.connect(database)) as opened:
        return {title for (title,) in opened.execute("SELECT title FROM conversations")}


def update_and_return(computer: Computer, count: int, names: list[str]) -> None:
    computer.updates.offer(computer.new_version, computer.new)
    computer.start()
    names.append(f"old{count}")
    computer.work(names[-1])
    before = computer.everything()
    computer.update()
    if count % 2 == 0:
        computer.start_during_the_trial()
    wait_until("the new version to be kept", 400, lambda: computer.step() == "kept")
    computer.serves(computer.new_version)
    computer.unchanged(before, names, "after the update")
    later = f"new{count}"
    computer.work(later)

    chosen = Path(tempfile.gettempdir()).resolve() / f"lumenchosen{os.getpid()}"
    chosen.mkdir()
    try:
        computer.desktop.ask_to_go_back(computer)
        computer.desktop.pick_folder(chosen)
        computer.desktop.agree()
        wait_until("the return to the old version", 240, lambda: computer.step() == "returned")
        computer.serves(computer.old_version)
        computer.unchanged(before, names, "after going back")
        assert not computer.finds(later), "the old version holds work from after its copy"
        exported = titles(chosen / f"lumen-{computer.new_version}/lumen.db")
        assert {f"conversation {name}" for name in (*names, later)} <= exported, f"the export holds {exported}"
        newer = titles(computer.folder / "data-before-update/newer-data/lumen.db")
        assert f"conversation {later}" in newer, "the newer data was not kept"
    finally:
        shutil.rmtree(chosen)
    computer.forget_the_return()


def replace_by_hand(computer: Computer, count: int, names: list[str]) -> None:
    computer.start()
    names.append(f"old{count}")
    computer.work(names[-1])
    before = computer.everything()
    computer.stop()
    saved = computer.folder / f"saved{count}"
    computer.desktop.lumen("backup", str(saved))
    computer.desktop.install(computer.new)
    computer.start(computer.new_version)
    computer.unchanged(before, names, "after the new version was installed")
    later = f"new{count}"
    computer.work(later)
    computer.stop()

    newer = computer.data.rename(computer.folder / f"newer{count}")
    computer.desktop.install(computer.old)
    computer.desktop.lumen("restore", str(saved))
    computer.start()
    computer.unchanged(before, names, "after the backup was restored")
    assert not computer.finds(later), "the old version holds work from after its backup"
    assert f"conversation {later}" in titles(newer / "lumen.db"), "the newer data was not kept"


def damaged(computer: Computer, content: bytes) -> Path:
    package = computer.folder / computer.new.name
    package.write_bytes(content)
    return package


def failure(computer: Computer, kind: str, names: list[str]) -> None:
    package = computer.new
    if kind == "a package that is not a program":
        package = damaged(computer, b"this is not a program\n" * 1000)
    elif kind == "an installation that is cut off" and not WINDOWS:
        package = damaged(computer, computer.new.read_bytes()[: computer.new.stat().st_size // 2])
    computer.updates.offer(computer.new_version, package)
    computer.start()
    names.append(f"kept{len(names)}")
    computer.work(names[-1])
    before = computer.everything()
    computer.update()
    if kind == "a server that keeps stopping":
        computer.kill_new_servers()
    elif kind == "a program that stops":
        computer.kill_new_program()
    elif kind == "an installation that is cut off" and WINDOWS:
        computer.desktop.cut_installation(computer.new.name)
    wait_until("the update to be undone", 400, lambda: computer.step() == "returned")
    computer.serves(computer.old_version)
    computer.unchanged(before, names, f"after {kind}")
    computer.forget_the_return()


FAILURES = (
    "a server that keeps stopping",
    "a program that stops",
    "an installation that is cut off",
    "a package that is not a program",
)


def show_logs(computer: Computer) -> None:
    print(f"step: {computer.state()}", file=sys.stderr)
    computer.desktop.show_windows()
    logs = [*computer.data.glob("*.log"), *computer.folder.glob("data-before-update/*.log")]
    for log in sorted(logs):
        text = log.read_text(encoding="utf-8", errors="replace")
        print(f"--- {log.name}\n{text[-4000:]}", file=sys.stderr)


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("old", type=Path)
    parser.add_argument("new", type=Path)
    parser.add_argument("--versions", nargs=2, required=True)
    parser.add_argument("--seed", required=True)
    parser.add_argument("--updates", type=int, default=0)
    parser.add_argument("--failures", type=int, default=0)
    parser.add_argument("--by-hand", type=int, default=0)
    options = parser.parse_args()
    assert servers() == 0, "a lumen process already runs on this computer"
    rounds: list[tuple[str, Callable[[Computer, list[str]], None]]] = [
        ("update and return", lambda computer, names, count=count: update_and_return(computer, count, names))
        for count in range(1, options.updates + 1)
    ]
    rounds += [
        (kind, lambda computer, names, kind=kind: failure(computer, kind, names))
        for kind in (FAILURES[count % len(FAILURES)] for count in range(options.failures))
    ]
    rounds += [
        ("replace by hand", lambda computer, names, count=count: replace_by_hand(computer, count, names))
        for count in range(1, options.by_hand + 1)
    ]
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as created:
        folder = Path(created).resolve()
        versions = (options.versions[0], options.versions[1])
        computer = Computer(folder, options.old.resolve(), options.new.resolve(), versions, options.seed)
        names: list[str] = []
        try:
            for count, (name, run) in enumerate(rounds, 1):
                started = time.monotonic()
                run(computer, names)
                computer.stop()
                print(f"{count} of {len(rounds)}, {name}: {len(names)} notes kept, {time.monotonic() - started:.0f} s")
                sys.stdout.flush()
        except BaseException:
            traceback.print_exc()
            show_logs(computer)
            with contextlib.suppress(Exception):
                computer.desktop.kill()
            raise
        computer.desktop.kill()


if __name__ == "__main__":
    main()
