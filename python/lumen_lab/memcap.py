import os
import sys
from collections.abc import Iterator
from contextlib import contextmanager
from pathlib import Path

CAPPED = "CAPEVAL_CAPPED"
KILLED = (-9, 137)
MEMORY_ERRORS = (
    "memoryerror",
    "out of memory",
    "cannot allocate memory",
    "can't allocate memory",
    "bad_alloc",
)


class OverBudget(RuntimeError):
    pass


class TrainingKilled(OverBudget):
    pass


def scope() -> Path | None:
    try:
        group = Path("/proc/self/cgroup").read_text().strip().splitlines()[-1].split(":", 2)[2]
    except (OSError, IndexError):
        return None
    return Path(f"/sys/fs/cgroup{group}") if group.endswith(".scope") else None


def oom_kills() -> int | None:
    folder = scope()
    try:
        if folder is None:
            raise FileNotFoundError("this process is not in a systemd scope")
        counts = dict(line.split() for line in (folder / "memory.events").read_text().splitlines())
        return int(counts["oom_kill"])
    except (OSError, KeyError, ValueError) as error:
        if os.environ.get(CAPPED) and sys.platform == "linux":
            raise RuntimeError(f"a capped run cannot count its OOM kills: {error}") from error
        return None


def ran_out(text: str) -> bool:
    lowered = text.lower()
    return any(sign in lowered for sign in MEMORY_ERRORS)


def check_exit(returncode: int, stderr: str, what: str) -> None:
    if returncode in KILLED or (returncode != 0 and ran_out(stderr)):
        raise OverBudget(f"{what} was killed: it fails the laptop limit")


class Watch:
    def __init__(self) -> None:
        self.before = oom_kills()

    def kills(self) -> int:
        after = oom_kills()
        return 0 if self.before is None or after is None else after - self.before

    def over(self, returncode: object = 0) -> bool:
        return returncode in KILLED or self.kills() > 0


@contextmanager
def budget(what: str) -> Iterator[None]:
    watch = Watch()
    message = f"{what} was killed: it fails the laptop limit"
    try:
        yield
    except OverBudget:
        raise
    except Exception as error:
        if watch.over(getattr(error, "returncode", 0)):
            raise OverBudget(message) from error
        raise
    if watch.kills():
        raise OverBudget(message)
