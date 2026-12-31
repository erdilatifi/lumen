import json
import math
import random
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from typing import Any

import llama
import prompted_dev

SEED = 0
ITEMS = 2000
SLOTS, CONTEXT = 4, 32768
BUDGET_HOURS = 0.7


def summary(records: list[dict[str, Any]]) -> dict[str, Any]:
    groups: dict[str, list[dict[str, Any]]] = {}
    for r in records:
        groups.setdefault(f"{r['kind']} {r['label']}", []).append(r)
    losses = [-math.log(max(1e-6, r["score"] if r["label"] else 1 - r["score"])) for r in records]
    return {
        "items": len(records),
        "agreement": {k: [sum((r["score"] >= 0.5) == bool(r["label"]) for r in v), len(v)] for k, v in sorted(groups.items())},
        "mean_loss": round(sum(losses) / len(losses), 4),
        "share_of_items_with_loss_over_0.1": round(sum(x > 0.1 for x in losses) / len(losses), 4),
    }


def main() -> None:
    subprocess.run([sys.executable, "-m", "pip", "install", "-q", "huggingface_hub[hf_transfer]"], check=True)
    from huggingface_hub import hf_hub_download

    started = time.time()
    source, name, revision = prompted_dev.MODEL[0], prompted_dev.MODEL[2], prompted_dev.MODEL[1]
    binary = llama.build()
    model = hf_hub_download(source, name, revision=revision, local_dir="/tmp/model")
    servers = [llama.Server(binary, model, gpu, 8080 + gpu, SLOTS, CONTEXT) for gpu in (0, 1)]
    path = next(llama.INPUT.rglob("document-rows.jsonl"))
    rows = random.Random(SEED).sample([json.loads(x) for x in path.read_text(encoding="utf-8").splitlines()], ITEMS)

    def work(at: int) -> dict[str, Any] | None:
        if time.time() - started > BUDGET_HOURS * 3600:
            return None
        row = rows[at]
        yes, no = servers[at % 2].masses(prompted_dev.PROMPTS["parts"].format(document=row["premise"], claim=row["claim"]))
        return {"kind": row["kind"], "label": row["label"], "words": len(row["premise"].split()),
                "score": yes / (yes + no) if yes + no > 0 else 0.5}

    with ThreadPoolExecutor(2 * SLOTS) as pool:
        records = [r for r in pool.map(work, range(len(rows))) if r is not None]
    Path(llama.OUT, "agreement-records.json").write_text(json.dumps(records), encoding="utf-8")
    print("DONE", json.dumps(summary(records)), "seconds", round(time.time() - started), flush=True)


if __name__ == "__main__":
    main()
