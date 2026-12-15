import glob
import json
import random
from dataclasses import dataclass
from pathlib import Path

from lumen_lab.aggrefact import SHARD_FORMAT, balanced_accuracy

DEFAULT_SHARDS = "benchmarks/results/aggrefact-2026-12-13-combiner-run1-shards"
FRACTIONS = (0.6, 0.2, 0.2)


@dataclass(frozen=True)
class Claim:
    subset: str
    index: int
    label: int
    pred: int
    score: float
    group: int


@dataclass
class Collection:
    name: str
    stream: list[Claim]
    holdout: list[Claim]
    eval: list[Claim]


def load_pool(shards: Path, system: str | None = None) -> dict[str, list[Claim]]:
    pool: dict[str, dict[int, Claim]] = {}
    for path in sorted(glob.glob(str(shards / "*.json"))):
        shard = json.loads(Path(path).read_text(encoding="utf-8"))
        if shard.get("format") != SHARD_FORMAT:
            raise ValueError(f"not an aggrefact shard: {path}")
        if shard.get("split") != "dev":
            raise ValueError(f"learn-sim reads dev shards only: {path} is {shard.get('split')}")
        names = list(shard["systems"])
        chosen = system or names[0]
        if chosen not in names:
            raise ValueError(f"{path} has no system {chosen}")
        subset = shard["subset"]
        for record in shard["records"]:
            entry = record["systems"].get(chosen)
            if entry is None or entry.get("pred") is None or entry.get("score") is None:
                continue
            claim = Claim(
                subset,
                record["i"],
                int(record["label"]),
                int(entry["pred"]),
                float(entry["score"]),
                int(record["doc_chars"]),
            )
            pool.setdefault(subset, {})[claim.index] = claim
    return {name: [claims[i] for i in sorted(claims)] for name, claims in sorted(pool.items())}


def shipped_bacc(pool: dict[str, list[Claim]]) -> float:
    values = []
    for claims in pool.values():
        value = balanced_accuracy([c.label for c in claims], [c.pred for c in claims])
        if value is not None:
            values.append(value)
    return 100 * sum(values) / len(values)


def split(pool: dict[str, list[Claim]], seed: int, subsets: list[str] | None = None) -> list[Collection]:
    out = []
    for name, claims in pool.items():
        if subsets is not None and name not in subsets:
            continue
        rng = random.Random(f"{seed}:split:{name}")
        groups: dict[int, list[Claim]] = {}
        for claim in claims:
            groups.setdefault(claim.group, []).append(claim)
        keys = sorted(groups)
        rng.shuffle(keys)
        total = len(claims)
        bounds = (FRACTIONS[0] * total, (FRACTIONS[0] + FRACTIONS[1]) * total)
        slices: list[list[Claim]] = [[], [], []]
        seen = 0
        for key in keys:
            part = 0 if seen < bounds[0] else 1 if seen < bounds[1] else 2
            slices[part].extend(groups[key])
            seen += len(groups[key])
        out.append(Collection(name, slices[0], slices[1], slices[2]))
    return out
