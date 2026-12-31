import json
import random
import subprocess
import sys
import time
from collections.abc import Callable
from pathlib import Path
from typing import Any

_PORTABLE = Path(globals().get("__file__", ".")).parent.parent / "portable"
if _PORTABLE.is_dir():
    sys.path += [str(_PORTABLE), str(_PORTABLE.parents[2] / "python" / "lumen_lab" / "trainmcp")]

import jobside
import checkpoint
import env
import store
import data
import overlap
import student
import distil
import train_b2

CHUNK, PAIR = 450, 505
REPLAY, OWN = 25 / 60, 15 / 60
DISTRACTOR = 0.25
STOP_HOURS = 11.0
START = "btm-b4-teacher-s0"
RESUME: dict[str, int] = {}


def around(focus: list[int], sizes: list[int], limit: int, rng: random.Random) -> list[int] | None:
    first, last = min(focus), max(focus)
    room = limit - sum(sizes[first : last + 1])
    if room < 0:
        return None
    while sides := [i for i in (first - 1, last + 1) if 0 <= i < len(sizes) and sizes[i] <= room]:
        pick = rng.choice(sides)
        room -= sizes[pick]
        first, last = min(first, pick), max(last, pick)
    return list(range(first, last + 1))


def pair(row: dict[str, Any], count: Callable[[str], int], rng: random.Random) -> tuple[str, str, float] | None:
    sizes = [count(s) for s in row["sentences"]]
    limit = min(CHUNK, PAIR - count(row["claim"]))
    focus = row["focus"]
    if focus is None:
        focus = list(range(len(sizes)))
    elif row["kind"] == "deletion" and rng.random() < DISTRACTOR:
        focus = [rng.randrange(len(sizes))]
    chosen = around(focus, sizes, limit, rng)
    if chosen is None:
        return None
    return " ".join(row["sentences"][i] for i in chosen), row["claim"], float(row["label"])


def mix(new: list[Any], replay: list[Any], own: list[Any]) -> list[Any]:
    rng = random.Random(student.SEED_DATA)
    return new + rng.sample(replay, round(REPLAY * len(new))) + rng.sample(own, min(len(own), round(OWN * len(new))))


def document_pairs() -> list[tuple[str, str, float]]:
    rows = [json.loads(x) for x in distil.one("document-rows.jsonl").read_text(encoding="utf-8").splitlines()]
    tokenizer = student.tokenizer_of(*student.MODELS["large"][:2])
    rng = random.Random(student.SEED_DATA)
    found = [pair(r, lambda text: len(tokenizer.tokenize(text)), rng) for r in rows]
    kept = [p for p in found if p is not None]
    print("document pairs", len(kept), "of", len(rows), flush=True)
    return kept


def start() -> dict[str, str]:
    folder = distil.one(f"{START}/fp32/config.json").parent
    return {"init": str(folder), "init_sha256": student.sha256(folder / "model.safetensors")}


def jobs(stop_at: float) -> list[dict[str, Any]]:
    made = [{"name": "btm-t1-large-s0", "arm": "stage2", "size": "large", **start()},
            {"name": "btm-t1-base-s0", "arm": "full", "size": "base"}]
    return [{**job, "seed": 0, "flip": 0.0, "start": RESUME.get(job["name"], 0), "stop_at": stop_at} for job in made]


def main() -> None:
    chosen = jobs(time.time() + STOP_HOURS * 3600)
    student.check_states(chosen)
    subprocess.run([sys.executable, "-m", "pip", "install", "-q", "onnx", "onnxruntime", "sentencepiece"], check=True)
    replay = train_b2.nli() + train_b2.vitaminc() + train_b2.openjev()
    new, own = document_pairs(), train_b2.clean_items(full=True)
    student.run(chosen, {"stage2": train_b2.write("stage2", mix(new, replay, own)),
                         "full": train_b2.write("full", replay + own + new)})


if __name__ == "__main__":
    main()
