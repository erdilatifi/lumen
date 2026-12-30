import json
import random
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor, as_completed
from pathlib import Path
from typing import Any

import llama

MODEL = ("google/gemma-4-E4B-it-qat-q4_0-gguf", "4b4a2c1d584be7264f87aac328a1bc739ce81b6c", "gemma-4-E4B_q4_0-it.gguf")
NAME = "gemma-4-e4b-q4"
PER_SUBSET = 1000
SEED = 0
LONGEST = 100000
SLOTS, CONTEXT = 4, 114688
BUDGET_HOURS = 4.5
PROMPTS = {
    "parts": (
        "Document:\n{document}\n\nClaim: {claim}\n\nIs every part of the claim stated by the document or a direct "
        "consequence of it? Check each name, number, relation, cause, time and qualifier. If any part is missing, "
        "stronger than the document, or attributed to the wrong thing, answer no. Answer with one word: yes or no."
    ),
    "plain": (
        "Document:\n{document}\n\nClaim: {claim}\n\nIs the claim supported by the document? A claim is supported when "
        "the information in it can be found in the document or follows from it. Answer with one word: yes or no."
    ),
}


def chosen(rows: int) -> list[int]:
    order = list(range(rows))
    random.Random(SEED).shuffle(order)
    return order[:PER_SUBSET]


def record(server: Any, index: int, row: dict[str, Any]) -> dict[str, Any]:
    document = row["doc"][:LONGEST]
    systems = {}
    for name, prompt in PROMPTS.items():
        started = time.time()
        yes, no = server.masses(prompt.format(document=document, claim=row["claim"]))
        score = yes / (yes + no) if yes + no > 0 else None
        systems[name] = {"score": score, "mass": yes + no, "pred": int(score is not None and score >= 0.5),
                         "ms": round(1000 * (time.time() - started), 1), "error": None if score is not None else "no answer"}
    return {"i": index, "label": int(row["label"]), "doc_chars": len(row["doc"]), "cut": len(row["doc"]) > LONGEST,
            "systems": systems}


def main() -> None:
    subprocess.run([sys.executable, "-m", "pip", "install", "-q", "huggingface_hub[hf_transfer]"], check=True)
    import pandas
    from huggingface_hub import hf_hub_download

    started = time.time()
    binary = llama.build()
    model = hf_hub_download(MODEL[0], MODEL[2], revision=MODEL[1], local_dir="/tmp/model")
    servers = [llama.Server(binary, model, gpu, 8080 + gpu, SLOTS, CONTEXT) for gpu in (0, 1)]
    frame = pandas.read_parquet(next(llama.INPUT.rglob("dev.parquet")))
    jobs = []
    for subset in sorted(frame["dataset"].unique()):
        rows = frame[frame["dataset"] == subset][["doc", "claim", "label"]].to_dict("records")
        jobs += [(subset, i, rows[i]) for i in chosen(len(rows))]
    jobs.sort(key=lambda job: len(job[2]["doc"]), reverse=True)
    print("claims", len(jobs), "longest", len(jobs[0][2]["doc"]), flush=True)
    found: dict[str, list[dict[str, Any]]] = {}

    def work(at: int) -> tuple[str, dict[str, Any]]:
        if time.time() - started > BUDGET_HOURS * 3600:
            raise SystemExit("time budget reached before every claim was scored")
        subset, index, row = jobs[at]
        return subset, record(servers[at % 2], index, row)

    with ThreadPoolExecutor(2 * SLOTS) as pool:
        for done, future in enumerate(as_completed([pool.submit(work, at) for at in range(len(jobs))]), 1):
            subset, scored = future.result()
            found.setdefault(subset, []).append(scored)
            if done % 250 == 0:
                print(f"{done}/{len(jobs)} {time.time() - started:.0f}s", flush=True)
    out = Path(llama.OUT, "shards")
    out.mkdir()
    for subset, records in found.items():
        shard = {"format": "lumen-aggrefact-shard/1", "split": "dev", "seed": SEED, "subset": subset,
                 "run": {"model": MODEL, "llama_cpp": llama.LLAMA_COMMIT, "max_per_subset": PER_SUBSET},
                 "systems": {name: {"name": f"{NAME} {name}", "prompt": text} for name, text in PROMPTS.items()},
                 "records": sorted(records, key=lambda r: r["i"])}
        (out / f"{subset}.json").write_text(json.dumps(shard), encoding="utf-8")
    everything = [r for records in found.values() for r in records]
    print("DONE", len(everything), "cut", sum(r["cut"] for r in everything), "no answer",
          sum(s["error"] is not None for r in everything for s in r["systems"].values()),
          "seconds", round(time.time() - started), flush=True)


if __name__ == "__main__":
    main()
