"""The smoke run, and the loop the CPU tests drive. Synthetic pairs only, so no data rows are involved.

On a service this is a trainmcp entry script; config.json may set `pairs`, `every` and `stop_after`.
"""

from __future__ import annotations

import hashlib
import json
import os
import random
import signal
from pathlib import Path
from typing import Any

try:
    from . import checkpoint, env, store
except ImportError:
    import checkpoint  # type: ignore[import-not-found,no-redef]
    import env  # type: ignore[import-not-found,no-redef]
    import store  # type: ignore[import-not-found,no-redef]

MODEL = ("microsoft/deberta-v3-small", "a36c739020e01763fe789b4b85e2df55d6180012")
TOKENIZER = ("Xenova/nli-deberta-v3-xsmall", "2a4f614a701367a02d51389039afc998faeda637")
BATCH = 16


def pairs(count: int) -> list[tuple[str, str, float]]:
    rng = random.Random(0)
    words = "amber birch cedar delta ember fjord grove harbor island juniper".split()
    out = []
    for _ in range(count):
        a, b = rng.sample(words, 2)
        claim = rng.choice((a, b))
        out.append((f"The box holds {a}.", f"The box holds {claim}.", float(claim == a)))
    return out


def fit(
    model: Any,
    batches: list[dict[str, Any]],
    folder: Path,
    session: Any = None,
    every: float = checkpoint.EVERY,
    stop_after: int = 0,
    fallback: list[Path] | None = None,
) -> tuple[list[float], checkpoint.Checkpointer]:
    """Trains from the last checkpoint and returns the losses of the steps run here.

    `stop_after` sends this process the SIGTERM a service would, before that step.
    """
    import torch

    checkpoint.deterministic()
    device = "cuda" if torch.cuda.is_available() else "cpu"
    model.to(device).train()
    optimiser = torch.optim.AdamW(model.parameters(), lr=1e-3, weight_decay=0.01)
    schedule = torch.optim.lr_scheduler.LinearLR(optimiser, 1.0, 0.1, len(batches))
    scaler = torch.amp.GradScaler(device, enabled=device == "cuda")
    tensors = [b[k] for b in batches for k in sorted(b)]
    plan = hashlib.sha256(b"".join(t.numpy().tobytes() for t in tensors)).hexdigest()
    holders = {"model": model, "optimiser": optimiser, "schedule": schedule, "scaler": scaler}
    checkpoints = checkpoint.Checkpointer(folder, plan, holders, session, every)
    losses: list[float] = []
    for step in range(checkpoints.resume(fallback), len(batches)):
        if stop_after and step == stop_after:
            signal.raise_signal(signal.SIGTERM)
        checkpoints.maybe(step)
        batch = {k: v.to(device) for k, v in batches[step].items()}
        target = batch.pop("target")
        with torch.amp.autocast(device, dtype=torch.float16, enabled=device == "cuda"):
            logits = model(**batch).logits
        logp = torch.log_softmax(logits.float(), -1)
        loss = -(target * logp[:, 1] + (1 - target) * logp[:, 0]).mean()
        scaler.scale(loss).backward()
        scaler.step(optimiser)
        scaler.update()
        optimiser.zero_grad(set_to_none=True)
        schedule.step()
        losses.append(loss.item())
    return losses, checkpoints


def main() -> None:
    import torch
    from transformers import AutoModelForSequenceClassification, AutoTokenizer

    config = json.loads(Path(os.environ["LUMEN_CONFIG"]).read_text(encoding="utf-8"))
    found = env.detect()
    run = os.environ["LUMEN_RUN"]
    session = store.open_run(run, found.service)
    if session is None:
        return
    torch.manual_seed(0)
    tokenizer = AutoTokenizer.from_pretrained(TOKENIZER[0], revision=TOKENIZER[1])
    model = AutoModelForSequenceClassification.from_pretrained(
        MODEL[0], revision=MODEL[1], num_labels=2, torch_dtype=torch.float32
    )
    rows = pairs(config.get("pairs", 2000))
    batches = []
    for start in range(0, len(rows), BATCH):
        chunk = rows[start : start + BATCH]
        encoded = tokenizer([p for p, _, _ in chunk], [c for _, c, _ in chunk], padding=True, return_tensors="pt")
        target = torch.tensor([y for _, _, y in chunk], dtype=torch.float32)
        batches.append(
            {"input_ids": encoded["input_ids"], "attention_mask": encoded["attention_mask"], "target": target}
        )
    try:
        losses, checkpoints = fit(
            model, batches, found.work / run, session, config.get("every", 120), config.get("stop_after", 0)
        )
        record = {
            "service": found.service,
            "gpu": found.gpu,
            "gpus": found.gpus,
            "resumed_from": checkpoints.first,
            "rng_restored": checkpoints.rng_restored,
            "last_loss": losses[-1] if losses else None,
            "environment": sorted(k for k in os.environ if k.startswith(("KAGGLE_", "LIGHTNING_", "COLAB_"))),
        }
        print("lumen smoke", json.dumps(record), flush=True)
    finally:
        session.close()


if __name__ == "__main__":
    main()
