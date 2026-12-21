import json
import os
import random
import re
import subprocess
import sys
import time
import urllib.request
from pathlib import Path

import student
import distil

SNLI = ("stanfordnlp/snli", "cdb5c3d5eed6ead6e5a341c8e56e669bb666725b", 50000)
MNLI = ("nyu-mll/multi_nli", "da70db2af9d09693783c3320c4249840212ee221", 100000)
VITAMINC = ("tals/vitaminc", "be6febb761b0b2807687e61e0b5282e459df2fa0", 80000)
OPENJEV = (
    ("ZefanCai/Open-Jev", "c67699e13d0ae25e35b77165a4b6b079bedc8aba", "data/release-v2-redistributable/train-*.parquet"),
    ("ZefanCai/Open-Jev-v1.1", "10ad6888333fa97f8c948192797bad3de3040802",
     "data/community-hard-mix-v2-redistributable/train-*.parquet"),
)
OPENJEV_CAP = 60000
TEACHER_REPEAT = 3
CLEAN_REPEAT = 2
CLEAN_KINDS = ("positive", "swap", "negation")
FLOOR_URL = "https://raw.githubusercontent.com/erdilatifi/lumen/068d8670664450ecc60d8436cdcfcc54c53e9896/benchmarks/labels/"
FLOOR_FILES = ("claims-swaps.jsonl", "claims-human-adjudicated.jsonl")
SHINGLE = 8
NEAR = 0.8
STRICT = 0.05
DROPPED = ("scope",)
SIZES = ("small", "base", "modernbert", "large")
GROUP = "main"
ARMS = ("g", "t")
STOP_HOURS = 0.0
NLI_CLASSES = (1.0, student.NEUTRAL, student.CONTRADICTED)
VITAMINC_CLASSES = {"SUPPORTS": 1.0, "NOT ENOUGH INFO": student.NEUTRAL, "REFUTES": student.CONTRADICTED}
RESUME = {"btm-b4-teacher-s0": 23191}
FINISHED = ("btm-b4-teacher-s0",) + tuple(f"btm-g-base{flip}-s{seed}" for flip in ("", "-f3", "-f6") for seed in (2, 3))
LOSS_CHECK = {"btm-b4-teacher-s0": {16000: 0.035, 17000: 0.010, 18000: 0.401}}


def jsonl_path(name: str) -> Path:
    return Path(f"/tmp/arm-{name}.jsonl")


def nli() -> list[tuple[str, str, float]]:
    from datasets import load_dataset

    rng = random.Random(student.SEED_DATA)
    out = []
    for repo, revision, size in (SNLI, MNLI):
        rows = load_dataset(repo, split="train", revision=revision)
        keep = [i for i, label in enumerate(rows["label"]) if label >= 0]
        chosen = rows.select(rng.sample(keep, size))
        out += [(r["premise"], r["hypothesis"], NLI_CLASSES[r["label"]]) for r in chosen]
    return out


def vitaminc() -> list[tuple[str, str, float]]:
    from huggingface_hub import hf_hub_download

    repo, revision, size = VITAMINC
    path = hf_hub_download(repo, "train.jsonl", repo_type="dataset", revision=revision)
    rows = [json.loads(x) for x in open(path, encoding="utf-8")]
    rows = random.Random(student.SEED_DATA).sample(rows, size)
    return [(r["evidence"], r["claim"], VITAMINC_CLASSES[r["label"]]) for r in rows]


def binary(pairs: list[tuple[str, str, float]]) -> list[tuple[str, str, float]]:
    return [(p, c, max(y, 0.0)) for p, c, y in pairs]


def english(text: str) -> bool:
    return sum(c.isascii() for c in text) >= 0.95 * max(1, len(text))


def openjev() -> list[tuple[str, str, float]]:
    import pandas
    from huggingface_hub import snapshot_download

    seen: set[tuple[str, str]] = set()
    out = []
    dropped = {"source": 0, "language": 0, "soft": 0, "duplicate": 0}
    for repo, revision, pattern in OPENJEV:
        root = Path(snapshot_download(repo, repo_type="dataset", revision=revision, allow_patterns=[pattern]))
        for path in sorted(root.glob(pattern)):
            frame = pandas.read_parquet(path)
            for row in frame[frame["kind"] == "noul"].itertuples():
                source = row.source.lower()
                if "customer-control" in source or "wanli" in source:
                    dropped["source"] += 1
                    continue
                state = json.loads(row.state_json)
                premise = state if isinstance(state, str) else json.dumps(state, ensure_ascii=False)
                if not english(premise) or not english(row.question):
                    dropped["language"] += 1
                    continue
                target = [float(x) for x in row.target]
                if len(target) != 2 or max(target) < 0.99:
                    dropped["soft"] += 1
                    continue
                if (premise, row.question) in seen:
                    dropped["duplicate"] += 1
                    continue
                seen.add((premise, row.question))
                out.append((premise, row.question, float(target[1] >= 0.99)))
    print("open-jev noul kept", len(out), "dropped", dropped, flush=True)
    random.Random(student.SEED_DATA).shuffle(out)
    return out[:OPENJEV_CAP]


def teacher_items() -> list[tuple[str, str, float]]:
    out = []
    items = sorted(student.INPUT.rglob("items.jsonl"))
    for path in items:
        name = "generator" if "generate" in str(path) else "program"
        rows = [json.loads(x) for x in path.read_text(encoding="utf-8").splitlines()]
        labels_path = next(student.INPUT.rglob(f"labels-{name}.jsonl"))
        labels = {}
        for line in labels_path.read_text(encoding="utf-8").splitlines():
            record = json.loads(line)
            labels[record["i"]] = record["p"]
        if len(labels) != len(rows):
            raise SystemExit(f"{name}: {len(labels)} labels for {len(rows)} items")
        out += [(r["premise"], r["claim"], labels[i]) for i, r in enumerate(rows)]
        print(name, len(rows), "teacher mean", round(sum(labels.values()) / len(labels), 3), flush=True)
    if len(out) == 0:
        raise SystemExit("no teacher items")
    return out


def words(text: str) -> list[str]:
    return re.findall(r"[a-z0-9]+", text.lower())


def shingles(tokens: list[str]) -> set[tuple[str, ...]]:
    return {tuple(tokens[i : i + SHINGLE]) for i in range(len(tokens) - SHINGLE + 1)}


def floor_rows() -> list[dict]:
    out = []
    for name in FLOOR_FILES:
        with urllib.request.urlopen(FLOOR_URL + name) as reply:
            out += [json.loads(x) for x in reply.read().decode("utf-8").splitlines()]
    return out


def apart(rows: list[dict], floor: list[dict]) -> list[dict]:
    claims = [words(r["claim"]) for r in floor]
    exact = {tuple(c) for c in claims}
    sets = [set(c) for c in claims]
    seen: set[tuple[str, ...]] = set()
    for r in floor:
        seen |= shingles(words(r["claim"])) | shingles(words(r["premise"]["text"]))

    def hit(row: dict) -> bool:
        claim = words(row["claim"])
        if tuple(claim) in exact or seen & (shingles(claim) | shingles(words(row["premise"]))):
            return True
        own = set(claim)
        return any(len(own & other) >= NEAR * len(own | other) for other in sets)

    bad = {r["group"] for r in rows if hit(r)}
    kept = [r for r in rows if r["group"] not in bad]
    print("floor overlap dropped", len(rows) - len(kept), "items in", len(bad), "groups of", len(rows), flush=True)
    return kept


def redesigned(rows: list[dict]) -> list[dict]:
    return [r for r in rows if r["kind"] not in DROPPED and (r["label"] == 1 or max(r["judges"]) < STRICT)]


def clean_items(full: bool = False) -> list[tuple[str, str, float]]:
    paths = [p for p in student.INPUT.rglob("items.jsonl") if "btm-b3" in str(p)]
    if len(paths) != 1:
        raise SystemExit(f"expected one B3 items file, found {len(paths)}")
    rows = [json.loads(x) for x in paths[0].read_text(encoding="utf-8").splitlines()]
    rows = redesigned(rows) if full else [r for r in rows if r["kind"] in CLEAN_KINDS]
    kept = apart(rows, floor_rows())
    counts = {k: sum(r["kind"] == k for r in kept) for k in sorted({r["kind"] for r in kept})}
    print("B3 items used", counts, "times", CLEAN_REPEAT, "for", CLEAN_KINDS, flush=True)
    return [(r["premise"], r["claim"], float(r["label"]))
            for r in kept for _ in range(CLEAN_REPEAT if r["kind"] in CLEAN_KINDS else 1)]


def write(name: str, pairs: list[tuple[str, str, float]]) -> Path:
    pairs = list(pairs)
    random.Random(student.SEED_DATA).shuffle(pairs)
    path = jsonl_path(name)
    with path.open("w", encoding="utf-8") as handle:
        for row in pairs:
            handle.write(json.dumps(row) + "\n")
    share = sum(max(y, 0.0) for _, _, y in pairs) / len(pairs)
    print("arm", name, len(pairs), "pairs, supported share", round(share, 3), flush=True)
    return path


def jobs(group: str) -> list[dict]:
    if group == "c2b-pilot":
        return [{"name": f"btm-c2b-base-s{seed}", "arm": "cg", "size": "base", "seed": seed, "flip": 0.0, "heads": 3}
                for seed in (0, 1)]
    if group == "c2b-teacher":
        return [{"name": "btm-c2b-teacher-s0", "arm": "cb4", "size": "large", "seed": 0, "flip": 0.0, "heads": 3}]
    if group == "teacher":
        return [{"name": "btm-b4-teacher-s0", "arm": "b4", "size": "large", "seed": 0, "flip": 0.0}]
    if group == "leftover":
        large = [{"name": f"btm-g-large-s{seed}", "arm": "g", "size": "large", "seed": seed, "flip": 0.0} for seed in (0, 1)]
        return jobs("teacher") + large
    if group == "resume":
        known = {job["name"]: job for job in jobs("teacher")}
        return [{**known[name], "start": start, "check": LOSS_CHECK.get(name, {})} for name, start in RESUME.items()]
    if group == "week":
        return jobs("teacher") + jobs("tolerance")
    if group == "students":
        return [{"name": f"btm-d-{size}-s{seed}", "arm": "d", "size": size, "seed": seed, "flip": 0.0}
                for size in ("small", "base", "modernbert") for seed in (0, 1)]
    if group == "tolerance":
        return [{"name": f"btm-g-base{'-f' + str(int(flip * 100)) if flip else ''}-s{seed}", "arm": "g",
                 "size": "base", "seed": seed, "flip": flip} for flip in (0.0, 0.03, 0.06) for seed in (2, 3)]
    if group == "first":
        return [{"name": f"btm-g-{size}-s0", "arm": "g", "size": size, "seed": 0, "flip": 0.0} for size in ("base", "small")]
    sizes = ("large",) if group == "large" else ("small", "base", "modernbert")
    out = [
        {"name": f"btm-{arm}-{size}-s{seed}", "arm": arm, "size": size, "seed": seed, "flip": 0.0}
        for size in sizes
        for arm in ("g", "t")
        for seed in (0, 1)
    ]
    if group != "large":
        out += [
            {"name": f"btm-g-base-f{int(flip * 100)}-s{seed}", "arm": "g", "size": "base", "seed": seed, "flip": flip}
            for flip in (0.03, 0.06)
            for seed in (0, 1)
        ]
    first = {job["name"] for job in jobs("first")}
    chosen = [job for job in out if job["name"] not in first and job["arm"] in ARMS]
    return sorted(chosen, key=lambda job: job["flip"] == 0.0)


def planned(group: str, stop_at: float) -> list[dict]:
    return [
        {"start": RESUME.get(job["name"], 0), "finished": job["name"] in FINISHED, **job, "stop_at": stop_at}
        for job in jobs(group)
    ]


def settings() -> dict:
    path = os.environ.get("LUMEN_CONFIG")
    return json.loads(Path(path).read_text(encoding="utf-8")) if path else {}


def main() -> None:
    config = settings()
    hours = float(config.get("stop_hours", STOP_HOURS))
    stop_at = time.time() + hours * 3600 if hours else 0.0
    chosen = planned(config.get("group", GROUP), stop_at)
    student.check_states(chosen)
    subprocess.run([sys.executable, "-m", "pip", "install", "-q", "onnx", "onnxruntime", "sentencepiece"], check=True)
    base = nli()
    arms = {job["arm"] for job in chosen}
    data = {}
    if "g" in arms:
        data["g"] = write("g", binary(base + vitaminc()) + openjev() + clean_items())
    if "b4" in arms:
        data["b4"] = write("b4", binary(base + vitaminc()) + openjev() + clean_items(full=True))
    if "d" in arms:
        data["d"] = write("d", binary(base + vitaminc()) + openjev() + clean_items(full=True) + distil.soft_pairs())
    if "t" in arms:
        data["t"] = write("t", binary(base) + teacher_items() * TEACHER_REPEAT)
    if "cg" in arms:
        data["cg"] = write("cg", base + vitaminc() + openjev() + clean_items())
    if "cb4" in arms:
        data["cb4"] = write("cb4", base + vitaminc() + openjev() + clean_items(full=True))
    student.run(chosen, data)


if __name__ == "__main__":
    main()
