"""The checkpoint lock and the job runner.

This one file is shipped into every job, so it uses only the standard library and, lazily, huggingface_hub.
It also runs on the laptop, where the MCP server takes the same lock before it starts anything.

The lock is section 2 of docs/plans/2026-12-multicloud-training.md: `runs/<run>/lock.json` in a private
Hugging Face model repository, changed only with `create_commit(parent_commit=...)`, which fails if the
branch moved since it was read.
"""

from __future__ import annotations

import json
import os
import signal
import subprocess
import sys
import tempfile
import threading
import time
from collections.abc import Callable, Mapping
from pathlib import Path
from typing import Any, Protocol

TTL = 20 * 60
REFRESH = 5 * 60
POLL = 60
GRACE = 120
ATTEMPTS = 5

# A value of None deletes the path.
Files = Mapping[str, "bytes | Path | None"]


class Conflict(Exception):
    """The branch moved between the read and the commit."""


class Store(Protocol):
    def head(self) -> str: ...
    def read(self, path: str, revision: str) -> bytes | None: ...
    def commit(self, files: Files, parent: str, message: str) -> None: ...
    def prepare(self, files: Files) -> None: ...
    def file(self, path: str, revision: str) -> Path: ...
    def lfs_sha256(self, path: str, revision: str) -> str | None: ...
    def squash(self) -> None: ...


class HubStore:
    """A private model repository. The token comes from HF_TOKEN or the `hf auth login` file."""

    def __init__(self, repo_id: str) -> None:
        from huggingface_hub import HfApi

        self.repo_id = repo_id
        self.api = HfApi()
        self.prepared: dict[str, tuple[Path, Any]] = {}

    def head(self) -> str:
        info = self.api.repo_info(self.repo_id, repo_type="model", revision="main")
        if not info.private:
            # Every lock and checkpoint call starts here, so weights never reach a public repository.
            raise RuntimeError(f"{self.repo_id} is not private; trained weights must stay private")
        return str(info.sha)

    def file(self, path: str, revision: str) -> Path:
        return Path(self.api.hf_hub_download(self.repo_id, path, revision=revision))

    def lfs_sha256(self, path: str, revision: str) -> str | None:
        found = self.api.get_paths_info(self.repo_id, [path], revision=revision)
        lfs = getattr(found[0], "lfs", None) if found else None
        return None if lfs is None else str(lfs.sha256)

    def prepare(self, files: Files) -> None:
        """Uploads large files before the head is read, so the commit after it is quick."""
        from huggingface_hub import CommitOperationAdd

        ready = {
            k: (v, CommitOperationAdd(path_in_repo=k, path_or_fileobj=v))
            for k, v in files.items()
            if isinstance(v, Path)
        }
        if ready:
            self.api.preupload_lfs_files(self.repo_id, [operation for _, operation in ready.values()])
            self.prepared.update(ready)

    def squash(self) -> None:
        """Drops history, so deleted checkpoints stop counting against storage."""
        self.api.super_squash_history(self.repo_id)

    def read(self, path: str, revision: str) -> bytes | None:
        from huggingface_hub.errors import EntryNotFoundError

        try:
            local = self.api.hf_hub_download(self.repo_id, path, revision=revision)
        except EntryNotFoundError:
            return None
        return Path(local).read_bytes()

    def download(self, run: str, dest: Path) -> list[str]:
        """The finished files of one run. Checkpoints stay on the Hub: they are gigabytes."""
        patterns = [f"runs/{run}/done/*", f"runs/{run}/latest.json"]
        self.api.snapshot_download(self.repo_id, allow_patterns=patterns, local_dir=dest)
        return sorted(p.relative_to(dest).as_posix() for p in (dest / "runs" / run).rglob("*") if p.is_file())

    def commit(self, files: Files, parent: str, message: str) -> None:
        from huggingface_hub import CommitOperationAdd, CommitOperationDelete
        from huggingface_hub.errors import HfHubHTTPError

        operations: list[Any] = []
        for k, v in files.items():
            if v is None:
                operations.append(CommitOperationDelete(path_in_repo=k))
                continue
            ready = self.prepared.get(k)
            operations.append(ready[1] if ready and ready[0] == v else CommitOperationAdd(k, v))
        try:
            self.api.create_commit(self.repo_id, operations, commit_message=message, parent_commit=parent)
        except HfHubHTTPError as error:
            if error.response is not None and error.response.status_code in (409, 412):
                raise Conflict(message) from error
            raise


class Lock:
    """The lock on one run name, held by one job."""

    def __init__(
        self,
        store: Store,
        run: str,
        holder: str,
        service: str,
        now: Callable[[], float] = time.time,
    ) -> None:
        self.store = store
        self.run = run
        self.holder = holder
        self.service = service
        self.now = now
        self.path = f"runs/{run}/lock.json"

    def read(self, revision: str | None = None) -> dict[str, Any] | None:
        data = self.store.read(self.path, revision or self.store.head())
        return None if data is None else dict(json.loads(data))

    def live_holder(self) -> str | None:
        lock = self.read()
        return str(lock["holder"]) if lock and lock["expires"] > self.now() else None

    def _write(
        self,
        decide: Callable[[dict[str, Any] | None], dict[str, Any] | None],
        files: Files | None = None,
    ) -> bool:
        """Commits the record `decide` returns, with `files`, onto the head it read. None refuses."""
        for _ in range(ATTEMPTS):
            head = self.store.head()
            record = decide(self.read(head))
            if record is None:
                return False
            body = json.dumps(record, indent=2, sort_keys=True).encode()
            try:
                self.store.commit({**(files or {}), self.path: body}, head, f"lock {self.run}: {self.holder}")
            except Conflict:
                continue
            return True
        return False

    def _record(self, previous: dict[str, Any] | None, ttl: float) -> dict[str, Any]:
        now = self.now()
        mine = previous if previous and previous["holder"] == self.holder else None
        return {
            "holder": self.holder,
            "service": self.service,
            "started": mine["started"] if mine else now,
            "heartbeat": now,
            "expires": now + ttl,
            "stop": bool(mine and mine.get("stop")),
        }

    def acquire(self, ttl: float = TTL) -> bool:
        def decide(lock: dict[str, Any] | None) -> dict[str, Any] | None:
            if lock and lock["holder"] != self.holder and lock["expires"] > self.now():
                return None
            return self._record(lock, ttl)

        return self._write(decide)

    def commit(self, files: Files | None = None) -> bool:
        """Renews the lock and lands `files` (paths under `runs/<run>/`) in the same commit.

        False, with nothing written, if another job holds the run. A training script calls this for
        its checkpoints.
        """

        def decide(lock: dict[str, Any] | None) -> dict[str, Any] | None:
            return self._record(lock, TTL) if lock and lock["holder"] == self.holder else None

        placed = {f"runs/{self.run}/{k}": v for k, v in (files or {}).items()}
        if placed:
            self.store.prepare(placed)
        return self._write(decide, placed)

    def state(self) -> str:
        """`ok`, `stop` (someone asked this job to stop) or `lost` (another job holds the run)."""
        lock = self.read()
        if not lock or lock["holder"] != self.holder:
            return "lost"
        return "stop" if lock.get("stop") else "ok"

    def request_stop(self, release: bool = False) -> bool:
        """Marks the holder's job to stop. `release` also frees the run, for a job already killed."""

        def decide(lock: dict[str, Any] | None) -> dict[str, Any] | None:
            if not lock or lock["holder"] != self.holder:
                return None
            return {**lock, "stop": True, "expires": 0 if release else lock["expires"]}

        return self._write(decide)

    def release(self) -> bool:
        def decide(lock: dict[str, Any] | None) -> dict[str, Any] | None:
            if not lock or lock["holder"] != self.holder:
                return None
            return {**lock, "expires": 0}

        return self._write(decide)


def _end(child: subprocess.Popen[bytes]) -> None:
    """Asks the entry script and its own children to stop, then kills them."""
    if sys.platform != "win32":
        os.killpg(child.pid, signal.SIGTERM)
    else:
        child.terminate()
    try:
        child.wait(GRACE)
    except subprocess.TimeoutExpired:
        if sys.platform != "win32":
            os.killpg(child.pid, signal.SIGKILL)
        else:
            child.kill()
        child.wait()


def supervise(
    lock: Lock,
    argv: list[str],
    env: Mapping[str, str],
    max_seconds: float,
    outputs: Path,
    poll: float = POLL,
    stopping: threading.Event | None = None,
) -> int:
    """Runs the entry script only while this job holds the lock. Returns its exit code.

    0 without running anything if the run is held elsewhere or was stopped before it began.
    """
    if not lock.acquire():
        print(f"lumen: run {lock.run} is held by {lock.live_holder()}; not starting", flush=True)
        return 0
    if lock.state() == "stop":
        print("lumen: stop was requested before the start", flush=True)
        lock.release()
        return 0
    stopping = stopping or threading.Event()
    started = refreshed = lock.now()
    child = subprocess.Popen(argv, env=dict(env), start_new_session=True)
    reason = ""
    checked = time.monotonic()
    try:
        while child.poll() is None:
            # Wake every second so a finished script frees the GPU at once; read the lock every `poll`.
            if stopping.wait(min(poll, 1.0)):
                reason = "the service asked the job to stop"
            elif lock.now() - started >= max_seconds:
                reason = "the time limit was reached"
            elif time.monotonic() - checked >= poll:
                checked = time.monotonic()
                try:
                    state = lock.state()
                    if state == "ok" and lock.now() - refreshed >= REFRESH:
                        state = "ok" if lock.commit() else "lost"
                        refreshed = lock.now()
                except Exception as error:
                    print(f"lumen: heartbeat failed: {type(error).__name__}", flush=True)
                    state = "lost" if lock.now() - refreshed >= TTL else "ok"
                if state == "stop":
                    reason = "stop was requested"
                elif state == "lost":
                    reason = "the lock was lost"
            if reason:
                print(f"lumen: stopping, {reason}", flush=True)
                _end(child)
        code = child.wait()
        if code == 0 and not reason:
            done = {f"done/{p.relative_to(outputs).as_posix()}": p for p in outputs.rglob("*") if p.is_file()}
            if done and not lock.commit(done):
                print("lumen: the lock was lost; outputs were not uploaded", flush=True)
                return 1
        return 1 if reason else code
    finally:
        if child.poll() is None:
            _end(child)
        lock.release()


def _hub_token_from_kaggle() -> None:
    if os.environ.get("HF_TOKEN"):
        return
    try:
        from kaggle_secrets import UserSecretsClient  # type: ignore[import-not-found]

        os.environ["HF_TOKEN"] = UserSecretsClient().get_secret("HF_TOKEN")
    except Exception:
        pass


def main(work: Path) -> int:
    """The entry point inside a job: `work` holds job.json, the entry script and its files."""
    job = json.loads((work / "job.json").read_text(encoding="utf-8"))
    _hub_token_from_kaggle()
    if not os.environ.get("HF_TOKEN"):
        print("lumen: not configured: add HF_TOKEN to this service's secret store", flush=True)
        return 2
    pip = [sys.executable, "-m", "pip", "install", "-q"]
    try:
        import huggingface_hub  # noqa: F401
    except ImportError:
        subprocess.run([*pip, "huggingface_hub==2.4.0"], check=True)
    if (work / "requirements.txt").is_file():
        subprocess.run([*pip, "--require-hashes", "-r", str(work / "requirements.txt")], check=True)

    kaggle = Path("/kaggle/working")
    outputs = (kaggle if kaggle.is_dir() else Path(tempfile.mkdtemp(prefix="lumen-"))) / "outputs"
    outputs.mkdir(parents=True, exist_ok=True)
    config = work / "config.json"
    config.write_text(json.dumps(job["config"]), encoding="utf-8")
    env = {
        **os.environ,
        "PYTHONPATH": os.pathsep.join(filter(None, [str(work), os.environ.get("PYTHONPATH")])),
        "PYTHONUNBUFFERED": "1",
        "HF_HUB_DISABLE_PROGRESS_BARS": "1",
        "LUMEN_CONFIG": str(config),
        "LUMEN_OUTPUT_DIR": str(outputs),
        "LUMEN_RUN": job["run"],
        "LUMEN_TRAIN_STATE_REPO": job["repo"],
        "LUMEN_LOCK_HOLDER": job["holder"],
        "LUMEN_SERVICE": job["service"],
    }
    stopping = threading.Event()
    signal.signal(signal.SIGTERM, lambda *_: stopping.set())
    lock = Lock(HubStore(job["repo"]), job["run"], job["holder"], job["service"])
    return supervise(
        lock, [sys.executable, str(work / "entry.py")], env, job["max_seconds"], outputs, stopping=stopping
    )
