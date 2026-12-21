import argparse
import json
import random
from pathlib import Path
from typing import Any

READ = 1000
READ_SEED = 0
DECIDO_SEED = 4
DECIDO_CLAIMS = 300
DRAW_SEED = 20261221
PER_CLASS = 400
FRESH = ("ExpertQA", "FactCheck-GPT", "Lfqa", "RAGTruth", "Reveal", "TofuEval-MediaS", "TofuEval-MeetB")
OLD_DEV_A = ("AggreFact-CNN", "AggreFact-XSum", "ClaimVerify", "Wice")
DATASET = "lytang/LLM-AggreFact"
REVISION = "981dfd0bd8e58e7238a9ab92b2e6ea44bce918e4"
BENCH = Path(__file__).resolve().parents[2]
ITEMS = BENCH / "results" / "btm-c2-teacher-items.jsonl"


def unread(n: int) -> list[int]:
    order = list(range(n))
    random.Random(READ_SEED).shuffle(order)
    return order[READ:]


def decido(sizes: dict[str, int]) -> dict[str, set[int]]:
    rng = random.Random(DECIDO_SEED)
    names = sorted(sizes)
    out = {}
    for at, name in enumerate(names):
        take = DECIDO_CLAIMS // len(names) + (at < DECIDO_CLAIMS % len(names))
        out[name] = set(rng.sample(range(sizes[name]), take))
    return out


def fresh(labels: list[int], excluded: set[int]) -> list[tuple[int, int]]:
    pool = [i for i in unread(len(labels)) if i not in excluded]
    out = []
    for value in (0, 1):
        members = [i for i in pool if labels[i] == value]
        random.Random(DRAW_SEED).shuffle(members)
        out += [(i, value) for i in members[:PER_CLASS]]
    return sorted(out)


def sets(labels: dict[str, list[int]], items: list[dict[str, Any]]) -> dict[str, dict[str, list[list[int]]]]:
    skip = decido({name: len(values) for name, values in labels.items()})
    measure = {name: [list(p) for p in fresh(labels[name], skip[name])] for name in FRESH}
    fit: dict[str, list[list[int]]] = {}
    for item in items:
        pair = [int(item["i"]), int(item["label"])]
        side = measure if item["subset"] in OLD_DEV_A and not item["dev_b"] else fit
        side.setdefault(item["subset"], []).append(pair)
    return {
        "fit": {k: sorted(v) for k, v in sorted(fit.items())},
        "measure": {k: sorted(v) for k, v in sorted(measure.items())},
    }


def dev_labels() -> dict[str, list[int]]:
    import pandas
    from huggingface_hub import hf_hub_download

    path = hf_hub_download(DATASET, "data/dev-00000-of-00001.parquet", repo_type="dataset", revision=REVISION)
    frame = pandas.read_parquet(path, columns=["dataset", "label"])
    return {
        name: [int(x) for x in frame[frame["dataset"] == name]["label"]] for name in sorted(frame["dataset"].unique())
    }


def main() -> None:
    parser = argparse.ArgumentParser(description="Draw the C2b fit and measure sets as (i, label) per subset")
    parser.add_argument("--out", required=True)
    args = parser.parse_args()
    items = [json.loads(line) for line in ITEMS.read_text(encoding="utf-8").splitlines()]
    result = sets(dev_labels(), items)
    Path(args.out).write_text(json.dumps(result, indent=1) + "\n", encoding="utf-8")
    for side, groups in result.items():
        print(side, {k: (len(v), sum(y for _, y in v)) for k, v in groups.items()}, flush=True)


if __name__ == "__main__":
    main()
