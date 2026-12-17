"""Saving on a clock and on a signal, and resuming exactly: model, optimiser and random state."""

from __future__ import annotations

import os
import random
import signal
import time
from collections.abc import Mapping
from pathlib import Path
from typing import Any

EVERY = 30 * 60


class Interrupted(SystemExit):
    """The job was told to stop. A checkpoint is written and the next start resumes."""


def deterministic() -> None:
    import torch

    torch.backends.cudnn.benchmark = False
    torch.use_deterministic_algorithms(True, warn_only=True)


def rng_state() -> dict[str, Any]:
    """Only plain values and tensors, so `torch.load(weights_only=True)` reads it."""
    import numpy as np
    import torch

    name, keys, position, has_gauss, cached = np.random.get_state()
    return {
        "python": random.getstate(),
        "numpy": (str(name), keys.tolist(), int(position), int(has_gauss), float(cached)),
        "torch": torch.get_rng_state(),
        "cuda": torch.cuda.get_rng_state_all() if torch.cuda.is_available() else [],
    }


def restore_rng(state: Mapping[str, Any]) -> None:
    import numpy as np
    import torch

    random.setstate(state["python"])
    name, keys, position, has_gauss, cached = state["numpy"]
    np.random.set_state((name, np.array(keys, dtype=np.uint32), position, has_gauss, cached))
    torch.set_rng_state(state["torch"])
    if state["cuda"] and torch.cuda.is_available():
        torch.cuda.set_rng_state_all(state["cuda"])


class Checkpointer:
    """`holders` have `state_dict`/`load_state_dict`. `session` is None when only the local file is kept."""

    def __init__(
        self,
        folder: Path,
        plan: str,
        holders: Mapping[str, Any],
        session: Any = None,
        every: float = EVERY,
        meta: Mapping[str, Any] | None = None,
    ) -> None:
        self.path = folder / "state.pt"
        self.plan = plan
        self.holders = holders
        self.session = session
        self.every = every
        self.meta = dict(meta or {})
        self.signalled = False
        self.rng_restored: bool | None = None
        self.saved_at = time.monotonic()
        self.first = 0
        for name in ("SIGTERM", "SIGINT"):
            signal.signal(getattr(signal, name), self._flag)

    def _flag(self, *_: object) -> None:
        self.signalled = True

    def resume(self, fallback: list[Path] | None = None) -> int:
        """The next step to run. The store's latest comes first, then the first fallback file."""
        import torch

        latest = self.session.latest() if self.session else None
        source = self.session.fetch(latest) if self.session and latest else next(iter(fallback or []), None)
        if source is None:
            return 0
        state = torch.load(source, map_location="cpu", weights_only=True)
        if state["plan"] != self.plan:
            raise SystemExit(f"{source} was made with other data or settings")
        for key, holder in self.holders.items():
            if state[key]:  # a disabled GradScaler saves an empty dict and refuses to load one
                holder.load_state_dict(state[key])
        self.rng_restored = "rng" in state
        if self.rng_restored:
            restore_rng(state["rng"])
        self.first = int(state["step"])
        return self.first

    def save(self, step: int) -> None:
        import torch

        if self.session:
            self.session.wait(strict=False)  # the upload thread reads the file this replaces
        self.path.parent.mkdir(parents=True, exist_ok=True)
        partial = self.path.with_suffix(".tmp")
        kept = {key: holder.state_dict() for key, holder in self.holders.items()}
        torch.save({**kept, "rng": rng_state(), "plan": self.plan, "step": step}, partial)
        os.replace(partial, self.path)
        if self.session:
            self.session.save(self.path, step, {**self.meta, "plan": self.plan})
        self.saved_at = time.monotonic()

    def maybe(self, step: int, stop_at: float = 0.0) -> bool:
        """Call before batch `step`. True means the time limit was reached and the state is saved.

        Raises Interrupted after a signal, and SystemExit without writing if the lock was lost.
        """
        if self.session and self.session.lost.is_set():
            raise SystemExit("lumen: the lock was lost; stopping without a checkpoint")
        over = bool(stop_at) and time.time() > stop_at
        if not (self.signalled or over):
            if step > self.first and time.monotonic() - self.saved_at >= self.every:
                self.save(step)
            return False
        if step:
            self.save(step)
            if self.session:
                self.session.wait()
        if self.signalled:
            raise Interrupted(f"lumen: interrupted at step {step}")
        return True
