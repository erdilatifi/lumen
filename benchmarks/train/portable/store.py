"""Checkpoints of one run in the private state repository, written only while this job holds its lock."""

from __future__ import annotations

import hashlib
import json
import os
import threading
import uuid
from collections.abc import Mapping
from pathlib import Path
from typing import Any

try:
    import jobside  # type: ignore[import-not-found]  # copied next to the script inside a trainmcp job
except ImportError:
    from lumen_lab.trainmcp import jobside

KEEP = 2
SQUASH_EVERY = 24 * 3600


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for block in iter(lambda: handle.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


class Session:
    """One run: its lock, a heartbeat, and uploads that go on while training does."""

    def __init__(self, lock: jobside.Lock, heartbeat: float | None = jobside.REFRESH) -> None:
        self.lock = lock
        self.lost = threading.Event()
        self.error: Exception | None = None
        self._closed = threading.Event()
        self._upload: threading.Thread | None = None
        self._refreshed = lock.now()
        if heartbeat:
            threading.Thread(target=self._beat, args=(heartbeat,), daemon=True).start()

    def _beat(self, every: float) -> None:
        while not self._closed.wait(every):
            self.beat()

    def beat(self) -> None:
        try:
            if not self.lock.commit():
                self.lost.set()
            self._refreshed = self.lock.now()
        except Exception as error:
            print(f"lumen: heartbeat failed: {type(error).__name__}", flush=True)
            if self.lock.now() - self._refreshed >= jobside.TTL:
                self.lost.set()

    def _read(self, name: str) -> dict[str, Any] | None:
        data = self.lock.store.read(f"runs/{self.lock.run}/{name}", self.lock.store.head())
        return None if data is None else dict(json.loads(data))

    def latest(self) -> dict[str, Any] | None:
        return self._read("latest.json")

    def finished(self) -> bool:
        return self._read("done/train.json") is not None

    def fetch(self, latest: Mapping[str, Any]) -> Path:
        """Downloads the checkpoint `latest.json` names. A wrong hash stops the run before anything is loaded."""
        store = self.lock.store
        head = store.head()
        path = f"runs/{self.lock.run}/{latest['file']}"
        local = store.file(path, head)
        pointer = store.lfs_sha256(path, head)
        found = sha256(local)
        if found != latest["sha256"] or (pointer is not None and pointer != found):
            raise SystemExit(f"{path}: hash mismatch; nothing was loaded and nothing was changed")
        return local

    def save(self, path: Path, step: int, meta: Mapping[str, Any]) -> None:
        """Uploads `path` in the background. `wait` returns once it is in, or raises."""
        self.wait(strict=False)
        self._upload = threading.Thread(target=self._save, args=(path, step, dict(meta)))
        self._upload.start()

    def _save(self, path: Path, step: int, meta: dict[str, Any]) -> None:
        try:
            old = self.latest() or {}
            name = f"state-{step}.pt"
            kept = [f for f in old.get("kept", []) if f != name]
            now = self.lock.now()
            squash = now - old.get("squashed", now) >= SQUASH_EVERY
            latest = {
                **meta,
                "step": step,
                "file": name,
                "sha256": sha256(path),
                "service": self.lock.service,
                "time": now,
                "kept": [*kept, name][-KEEP:],
                "squashed": now if squash else old.get("squashed", now),
            }
            files: dict[str, bytes | Path | None] = {f: None for f in [*kept, name][:-KEEP]}
            files[name] = path
            files["latest.json"] = json.dumps(latest, indent=2, sort_keys=True).encode()
            if not self.lock.commit(files):
                self.lost.set()
                return
            self.error = None
            print(f"lumen: checkpoint {self.lock.run} step {step} uploaded", flush=True)
            if squash:
                self.lock.store.squash()
        except Exception as error:
            self.error = error
            print(f"lumen: checkpoint upload failed: {type(error).__name__}", flush=True)

    def wait(self, strict: bool = True) -> None:
        if self._upload is not None:
            self._upload.join()
            self._upload = None
        if strict and (self.error is not None or self.lost.is_set()):
            raise RuntimeError("the last checkpoint was not uploaded") from self.error

    def done(self, folder: Path) -> None:
        files: dict[str, bytes | Path | None] = {
            f"done/{p.relative_to(folder).as_posix()}": p for p in folder.rglob("*") if p.is_file()
        }
        if not self.lock.commit(files):
            raise RuntimeError(f"run {self.lock.run}: the lock was lost; the outputs were not uploaded")

    def close(self) -> None:
        self.wait(strict=False)
        self._closed.set()
        # A lock inherited from the trainmcp runner is the runner's to release.
        if self.lock.holder != os.environ.get("LUMEN_LOCK_HOLDER") or self.lock.run != os.environ.get("LUMEN_RUN"):
            self.lock.release()


def open_run(run: str, service: str, store: jobside.Store | None = None) -> Session | None:
    """The session for `run`, or None if another job holds it.

    Without `store` or LUMEN_TRAIN_STATE_REPO there is nowhere to upload, so it raises.
    """
    store = store or jobside.HubStore(os.environ["LUMEN_TRAIN_STATE_REPO"])
    inherited = os.environ.get("LUMEN_LOCK_HOLDER") if run == os.environ.get("LUMEN_RUN") else None
    lock = jobside.Lock(store, run, inherited or f"{service}-{run}-{uuid.uuid4().hex[:8]}", service)
    if not lock.acquire():
        print(f"lumen: run {run} is held by {lock.live_holder()}; not training it", flush=True)
        return None
    return Session(lock)
