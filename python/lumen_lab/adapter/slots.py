from __future__ import annotations

import os
import sys
import time
from collections.abc import Iterator
from contextlib import contextmanager
from pathlib import Path
from typing import IO

from lumen_lab.paths import ROOT

POLL_SECONDS = 5.0


def folder() -> Path:
    named = os.environ.get("LUMEN_DATA_DIR")
    return (Path(named) if named else ROOT / "data") / "learn-slots"


def lock(handle: IO[bytes]) -> bool:
    try:
        if sys.platform == "win32":
            import msvcrt

            msvcrt.locking(handle.fileno(), msvcrt.LK_NBLCK, 1)
        else:
            import fcntl

            fcntl.flock(handle.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
    except OSError:
        return False
    return True


@contextmanager
def slot(limit: int, where: Path | None = None, poll: float = POLL_SECONDS) -> Iterator[int]:
    where = where or folder()
    where.mkdir(parents=True, exist_ok=True)
    while True:
        for index in range(max(1, limit)):
            with (where / f"learn-{index}.lock").open("a+b") as handle:
                if lock(handle):
                    yield index
                    return
        time.sleep(poll)
