import argparse
import contextlib
import os
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request
from collections.abc import Callable
from pathlib import Path

WINDOWS = os.name == "nt"
FORCE = getattr(signal, "SIGKILL", signal.SIGTERM)


def wait_until(what: str, limit: float, check: Callable[[], bool]) -> float:
    started = time.monotonic()
    while not check():
        if time.monotonic() - started > limit:
            raise AssertionError(f"not within {limit:.0f} s: {what}")
        time.sleep(0.1)
    return time.monotonic() - started


def servers() -> int:
    if WINDOWS:
        command = ["tasklist", "/FI", "IMAGENAME eq lumen.exe", "/NH"]
        return subprocess.run(command, capture_output=True, text=True).stdout.lower().count("lumen.exe")
    return len(subprocess.run(["pgrep", "-x", "lumen"], capture_output=True).stdout.split())


def reap_ended() -> None:
    with contextlib.suppress(ChildProcessError):
        while os.waitpid(-1, os.WNOHANG)[0]:
            pass


def windows_of_lumen() -> list[int]:
    reap_ended()
    found = subprocess.run(["pgrep", "-x", "lumen-desktop"], capture_output=True).stdout.split()
    return [int(process) for process in found]


def healthy(address: str) -> bool:
    try:
        with urllib.request.urlopen(f"{address}/health", timeout=5) as answer:
            return answer.status == 200
    except OSError:
        return False


def refused(address: str) -> bool:
    try:
        with urllib.request.urlopen(f"{address}/v1/collections", timeout=5):
            return False
    except urllib.error.HTTPError as error:
        return error.code == 401


def collections_answered(address: str, status: int) -> bool:
    with urllib.request.urlopen(f"{address}/metrics", timeout=5) as answer:
        lines = answer.read().decode().splitlines()
    counted = f'lumen_http_requests_total{{route="/v1/collections",status="{status}"}}'
    return any(line.startswith(counted) for line in lines)


UNFINISHED_SERVER = """import http.server, os, pathlib, sys, threading, time

secret = sys.stdin.readline().strip()
page = b"<img src=/never><script>lumenStartSecret.then((given) => fetch('/took', {headers: {given}}))</script>"


class Page(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path == "/never":
            time.sleep(60)
        if self.path == "/took" and self.headers["given"] == secret:
            pathlib.Path(os.environ["LUMEN_DATA_DIR"], "took").touch()
        self.send_response(200)
        self.send_header("content-type", "text/html")
        self.send_header("content-length", str(len(page)))
        self.end_headers()
        self.wfile.write(page)

    def log_message(self, *_):
        pass


server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Page)
threading.Thread(target=server.serve_forever, daemon=True).start()
print("127.0.0.1:%d" % server.server_port, flush=True)
sys.stdin.read()
os._exit(0)
"""


class App:
    def __init__(self, program: Path, data: Path, *arguments: str, **environment: str):
        self.program = program
        self.data = data
        self.environment = {**os.environ, "LUMEN_DATA_DIR": str(data), **environment}
        self.process = subprocess.Popen([program, *arguments], env=self.environment)

    def noted(self, start: str) -> list[str]:
        log = self.data / "desktop.log"
        if not log.exists():
            return []
        lines = log.read_text(encoding="utf-8").splitlines()
        return [line[len(start) :] for line in lines if line.startswith(start)]

    def wait_for(self, start: str, count: int, limit: float = 150) -> str:
        try:
            wait_until(f"{count} lines '{start}'", limit, lambda: len(self.noted(start)) >= count)
        except AssertionError:
            print(f"the program ended with {self.process.poll()}, its log holds:")
            for line in self.noted(""):
                print(line)
            raise
        return self.noted(start)[count - 1]

    def serving(self, start: int) -> str:
        address = self.wait_for("server listening ", start)
        wait_until("a healthy server", 30, lambda: healthy(address))
        wait_until("the web app in the window", 60, lambda: self.noted("page ").count(f"{address}/") >= start)
        assert refused(address), "another program reached the API without the secret"
        wait_until("an answered API request from the window", 60, lambda: collections_answered(address, 200))
        assert servers() == 1, f"{servers()} servers are running"
        return address

    def stopped_servers(self) -> int:
        return len(list((self.data / "crashes").glob("*-lumen-server.txt")))

    def kill_server(self) -> None:
        os.kill(int(self.noted("server started pid=")[-1]), FORCE)

    def end(self) -> None:
        self.process.kill()
        self.process.wait()
        wait_until("no server after the window was killed", 20, lambda: servers() == 0)


def crashes(app: App) -> None:
    first = app.serving(1)
    subprocess.run([app.program], env=app.environment, check=True, timeout=60)
    time.sleep(3)
    assert len(app.noted("server started ")) == 1, "a second start opened a second server"
    print("one instance: the second start left the work to the first")

    note = app.data / "opened note.md"
    note.write_text("# Opened\n\nThis file was opened with Lumen.\n", encoding="utf-8")
    subprocess.run([app.program, note], env=app.environment, check=True, timeout=60)
    wait_until("an opened file to be accepted", 30, lambda: collections_answered(first, 202))
    print("an opened file: the running server took it")

    for start in (2, 3, 4):
        app.kill_server()
        wait_until("a crash file for the stopped server", 30, lambda: app.stopped_servers() >= start - 1)
        wait_until(
            "the window to leave the stopped server",
            30,
            lambda: sum("?back=" in page for page in app.noted("page ")) >= start - 1,
        )
        assert app.serving(start) == first, "the server came back on another address"
        print(f"restart {start - 1}: the server and the web app are back on {first}")

    app.kill_server()
    app.wait_for("gave up", 1)
    wait_until("the failure screen", 30, lambda: any("?log=" in page for page in app.noted("page ")))
    time.sleep(3)
    assert len(app.noted("server started ")) == 4
    assert servers() == 0
    assert app.process.poll() is None, "the window closed instead of explaining"
    print("after 3 restarts: the failure screen is shown and no server runs")


def killed_window(app: App) -> None:
    app.serving(1)
    app.process.kill()
    app.process.wait()
    seconds = wait_until("no server after the window was killed", 20, lambda: servers() == 0)
    print(f"killed window: the server was gone after {seconds:.1f} s")


def copied_with_another_server(program: Path, folder: Path, server: str) -> Path:
    if program.name == "AppRun":
        shutil.copytree(program.parent, folder / "app", symlinks=True)
        window, place = folder / "app/AppRun", folder / "app/usr/bin/lumen"
    else:
        built = folder / "target/debug"
        built.mkdir(parents=True)
        (built / ".cargo-lock").touch()
        window, place = Path(shutil.copy(program, built)), built / "lumen"
    place.unlink(missing_ok=True)
    place.write_text(f"#!{sys.executable} -I\n{server}", encoding="utf-8")
    place.chmod(0o755)
    return window


def unfinished_page(program: Path) -> None:
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as created:
        folder = Path(created).resolve()
        window = copied_with_another_server(program, folder, UNFINISHED_SERVER)
        app = App(window, folder / "data")
        try:
            app.wait_for("server listening ", 1)
            seconds = wait_until("the secret on a page that never finishes", 20, (folder / "data/took").exists)
            print(f"unfinished page: it had the start secret after {seconds:.1f} s")
        finally:
            app.end()


def closed_window(app: App, idle: float) -> None:
    app.serving(1)
    time.sleep(idle)
    subprocess.run(["taskkill", "/PID", str(app.process.pid)], check=True)
    seconds = wait_until("the window to exit", 20, lambda: app.process.poll() is not None)
    wait_until("no server after the window was closed", 5, lambda: servers() == 0)
    print(f"closed after {idle:.0f} s idle: window and server were gone after {seconds:.1f} s")


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("program", type=Path)
    parser.add_argument("--idle", type=float, default=60)
    parser.add_argument("--closes", type=int, default=3)
    options = parser.parse_args()
    scenarios: list[Callable[[App], None]] = [crashes, killed_window]
    if WINDOWS:
        scenarios += [lambda app: closed_window(app, options.idle)] * options.closes
    assert servers() == 0, "a lumen process already runs on this computer"
    if not WINDOWS:
        unfinished_page(options.program.resolve())
    for scenario in scenarios:
        with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as data:
            app = App(options.program.resolve(), Path(data))
            try:
                scenario(app)
            except BaseException:
                for log in sorted(Path(data).glob("*.log")):
                    text = log.read_text(encoding="utf-8", errors="replace")
                    print(f"--- {log.name}\n{text[-4000:]}", file=sys.stderr)
                raise
            finally:
                app.end()


if __name__ == "__main__":
    main()
