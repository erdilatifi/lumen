from __future__ import annotations

import ctypes
import os
import random
import sys
import time
import warnings
from collections.abc import Callable, Iterator, Sequence
from contextlib import contextmanager, nullcontext
from dataclasses import dataclass, replace
from typing import Any

from lumen_lab.adapter.data import Example
from lumen_lab.adapter.fisher import log_odds
from lumen_lab.adapter.model import ALPHA, RANK, Adapter, Base, encode, prepare


class DoesNotFit(RuntimeError):
    pass


@dataclass(frozen=True)
class Settings:
    mode: str = "head"
    epochs: int = 3
    batch: int = 8
    learning_rate: float = 2e-4
    gamma: float = 1.0
    mu: float = 1.0
    nu: float = 0.01
    seed: int = 0
    rank: int = RANK
    alpha: int = ALPHA
    checkpointing: bool = True
    device: str = "cpu"
    precision: str = "fp32"


def probe_cuda() -> str:
    import torch

    try:
        if not torch.cuda.is_available():
            return "torch sees no CUDA device"
        torch.zeros(1, device="cuda").add_(1)
    except (RuntimeError, AssertionError) as e:
        return str(e)
    return ""


def place(adapter: Adapter, device: str) -> None:
    import torch

    adapter.model.to(torch.device(device))
    adapter.anchors = [(name, p, start.to(p.device)) for name, p, start in adapter.anchors]


@contextmanager
def deterministic(device: str, found: list[str]) -> Iterator[None]:
    if device == "cpu":
        yield
        return
    import torch

    os.environ.setdefault("CUBLAS_WORKSPACE_CONFIG", ":4096:8")
    before = torch.are_deterministic_algorithms_enabled()
    torch.use_deterministic_algorithms(True, warn_only=True)
    try:
        with warnings.catch_warnings(record=True) as caught:
            warnings.simplefilter("always")
            yield
        named = {str(w.message).split(" does not have")[0] for w in caught if "deterministic" in str(w.message)}
        found.extend(sorted(named))
    finally:
        torch.use_deterministic_algorithms(before)


def peak_rss() -> int:
    if sys.platform == "win32":

        class Counters(ctypes.Structure):
            _fields_ = [("cb", ctypes.c_ulong), ("faults", ctypes.c_ulong)] + [
                (name, ctypes.c_size_t) for name in ("peak", "set", "qpp", "qp", "qnpp", "qnp", "page", "peak_page")
            ]

        counters = Counters()
        counters.cb = ctypes.sizeof(counters)
        kernel = ctypes.WinDLL("kernel32")
        kernel.GetCurrentProcess.restype = ctypes.c_void_p
        kernel.K32GetProcessMemoryInfo.argtypes = [ctypes.c_void_p, ctypes.c_void_p, ctypes.c_ulong]
        kernel.K32GetProcessMemoryInfo(kernel.GetCurrentProcess(), ctypes.byref(counters), counters.cb)
        return int(counters.peak)
    import resource

    peak = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss
    return int(peak if sys.platform == "darwin" else peak * 1024)


def cycle(rows: Sequence[Example], rng: random.Random) -> Iterator[Example]:
    order = list(rows)
    while True:
        rng.shuffle(order)
        yield from order


def batches(
    trusted: Sequence[Example], rehearsal: Sequence[Example], size: int, rng: random.Random
) -> Iterator[tuple[list[Example], list[Example]]]:
    order = list(trusted)
    rng.shuffle(order)
    own = max(1, size // 2) if rehearsal else size
    replay = cycle(rehearsal, rng) if rehearsal else None
    for start in range(0, len(order), own):
        chunk = order[start : start + own]
        yield chunk, [next(replay) for _ in chunk] if replay else []


def cross_entropy(logits: Any, index: int, rows: Sequence[Example]) -> Any:
    import torch

    supported, other = log_odds(logits, index)
    label = torch.tensor([r.label for r in rows], dtype=supported.dtype, device=supported.device)
    weight = torch.tensor([r.weight for r in rows], dtype=supported.dtype, device=supported.device)
    return (-(label * supported + (1 - label) * other) * weight).mean()


def penalty(adapter: Adapter, fisher: dict[str, Any] | None, mu: float, nu: float) -> Any:
    import torch

    total = torch.zeros(())
    if adapter.params and adapter.params[0].device.type != "cpu":
        total = total.to(adapter.params[0].device)
    for name, delta in adapter.deltas():
        squared = delta**2
        total = total + nu / 2 * squared.sum()
        if fisher is not None:
            total = total + mu / 2 * (fisher[name] * squared).sum()
    return total


@contextmanager
def recomputed(model: Any, mode: str) -> Iterator[int]:
    from torch.utils.checkpoint import checkpoint

    encoder = getattr(model.base_model, "encoder", None)
    layers = list(getattr(encoder, "layer", None) or []) if mode != "head" else []
    for layer in layers:
        forward = layer.forward

        def run(*args: Any, _forward: Any = forward, **kwargs: Any) -> Any:
            return checkpoint(_forward, *args, use_reentrant=False, **kwargs)

        layer.forward = run
    try:
        yield len(layers)
    finally:
        for layer in layers:
            del layer.forward


class Forward:
    def __init__(
        self,
        base: Base,
        adapter: Adapter,
        rows: Sequence[Example],
        batch: int,
        cache: dict[tuple[str, str], Any] | None = None,
        device: str = "cpu",
    ) -> None:
        self.base = base
        self.device = device
        self.cache: dict[tuple[str, str], Any] = {} if cache is None or adapter.mode != "head" else cache
        if adapter.mode == "head":
            self.fill(rows, batch)

    def fill(self, rows: Sequence[Example], batch: int) -> None:
        import torch

        keys = sorted(
            {(r.premise, r.claim) for r in rows} - self.cache.keys(), key=lambda k: (len(k[0]) + len(k[1]), k)
        )
        with torch.no_grad():
            for start in range(0, len(keys), batch):
                chunk = keys[start : start + batch]
                ids, mask = self.encoded(chunk)
                hidden = self.base.model.deberta(input_ids=ids, attention_mask=mask).last_hidden_state
                self.cache.update(zip(chunk, hidden[:, :1].clone(), strict=True))

    def encoded(self, pairs: Sequence[tuple[str, str]]) -> tuple[Any, Any]:
        ids, mask = encode(self.base.tokenizer, pairs)
        if self.device == "cpu":
            return ids, mask
        return ids.to(self.device), mask.to(self.device)

    def __call__(self, rows: Sequence[Example]) -> Any:
        import torch

        model = self.base.model
        if self.cache:
            cached = torch.stack([self.cache[(r.premise, r.claim)] for r in rows])
            return model.classifier(model.pooler(cached))
        ids, mask = self.encoded([(r.premise, r.claim) for r in rows])
        return model(input_ids=ids, attention_mask=mask).logits


def train(
    base: Base,
    trusted: Sequence[Example],
    rehearsal: Sequence[Example],
    fisher: dict[str, Any] | None,
    settings: Settings,
    cache: dict[tuple[str, str], Any] | None = None,
) -> tuple[Adapter, dict[str, Any]]:
    import torch

    if not trusted:
        raise ValueError("training needs trusted labels")
    started = time.monotonic()
    rng = random.Random(settings.seed)
    base.model.eval()
    adapter = prepare(base.model, settings.mode, settings.seed, settings.rank, settings.alpha)
    device = settings.device
    if fisher is not None:
        fisher = {name: fisher[name] for name, _ in adapter.deltas()}
    if device != "cpu":
        place(adapter, device)
        if fisher is not None:
            fisher = {name: value.to(device) for name, value in fisher.items()}
    mixed = device != "cpu" and settings.precision == "fp16_on_cuda"
    scaler = torch.amp.GradScaler("cuda") if mixed else None
    replayed = list(rehearsal)
    if settings.mode == "head" and len(replayed) > len(trusted) * settings.epochs:
        replayed = rng.sample(replayed, len(trusted) * settings.epochs)
    nondeterministic: list[str] = []
    with deterministic(device, nondeterministic):
        forward = Forward(base, adapter, [*trusted, *replayed], settings.batch, cache, device)
        optimiser = torch.optim.AdamW(adapter.params, lr=settings.learning_rate, weight_decay=0.0)
        losses: list[float] = []
        steps = 0
        with recomputed(base.model, settings.mode) if settings.checkpointing else nullcontext():
            for _ in range(settings.epochs):
                total, count = 0.0, 0
                for own, replay in batches(trusted, replayed, settings.batch, rng):
                    optimiser.zero_grad(set_to_none=True)
                    for rows, scale in ((own, 1.0), (replay, settings.gamma)):
                        if rows:
                            with torch.autocast("cuda", dtype=torch.float16) if mixed else nullcontext():
                                part = scale * cross_entropy(forward(rows), base.supported_index, rows)
                            (scaler.scale(part) if scaler else part).backward()
                            total += float(part.detach())
                    part = penalty(adapter, fisher, settings.mu, settings.nu)
                    (scaler.scale(part) if scaler else part).backward()
                    total += float(part.detach())
                    if scaler:
                        scaler.step(optimiser)
                        scaler.update()
                    else:
                        optimiser.step()
                    count += 1
                    steps += 1
                losses.append(total / count)
    if device != "cpu":
        place(adapter, "cpu")
    return adapter, {
        "mode": settings.mode,
        "labels": len(trusted),
        "rehearsal_pairs": len(replayed),
        "fisher": fisher is not None,
        "epochs": settings.epochs,
        "steps": steps,
        "trainable_parameters": adapter.count(),
        "losses": losses,
        "seconds": round(time.monotonic() - started, 2),
        "peak_rss_bytes": peak_rss(),
        "threads": torch.get_num_threads(),
        "device": device,
        "nondeterministic_ops": nondeterministic,
    }


def train_with_fallback(
    load: Callable[[], Base],
    trusted: Sequence[Example],
    rehearsal: Sequence[Example],
    fisher_for: Callable[[Base], dict[str, Any] | None],
    settings: Settings,
) -> tuple[Base, Adapter, dict[str, Any]]:
    reason = ""
    if settings.device != "cpu":
        reason = probe_cuda()
        if not reason:
            import torch

            try:
                base = load()
                adapter, report = train(base, trusted, rehearsal, fisher_for(base), settings)
                return base, adapter, report
            except torch.cuda.OutOfMemoryError as e:
                raise DoesNotFit(f"does not fit in GPU memory: {e}") from e
            except (RuntimeError, AssertionError) as e:
                reason = str(e)
        print(f"lumen-lab: CUDA training failed ({reason}); training on the CPU", file=sys.stderr)
    base = load()
    adapter, report = train(base, trusted, rehearsal, fisher_for(base), replace(settings, device="cpu"))
    if reason:
        report["fallback"] = reason
    return base, adapter, report
