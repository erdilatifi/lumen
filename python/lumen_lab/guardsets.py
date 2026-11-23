import hashlib
import json
import re
from collections import Counter
from pathlib import Path
from typing import Any

SEED = 20261123
DEV_SHARE = 0.3
JACCARD = 0.6
FILES = {"numbers": ("number", "unit"), "dates": ("date", "version"), "identifiers": ("identifier", "entity")}
KEYS = {"id", "group", "kind", "set", "claim", "evidence", "expect", "note"}
TOKEN = re.compile(r"`[^`]*`|[A-Za-z][A-Za-z'_-]*|\S*\d\S*")
STOP = frozenset(
    "a an the and or but of in on at to for from by with as is are was were be been being it its this that these "
    "those has have had do does did not no than then so such into over under about after before during per each "
    "which who whom whose what when where while there their they them he she his her we our you your i".split()
)


def stem(word: str) -> str:
    for suffix in ("ing", "ed", "es", "s"):
        if len(word) > len(suffix) + 2 and word.endswith(suffix):
            return word[: -len(suffix)]
    return word


def reduced(claim: str) -> frozenset[str]:
    out = set()
    for token in TOKEN.findall(claim):
        if token.startswith("`") or any(c.isdigit() for c in token) or token[0].isupper():
            out.add("<v>")
        elif token.lower() not in STOP:
            out.add(stem(token.lower()))
    return frozenset(out)


def jaccard(a: frozenset[str], b: frozenset[str]) -> float:
    return len(a & b) / len(a | b) if a | b else 1.0


def valid(row: Any, name: str) -> bool:
    return (
        isinstance(row, dict)
        and set(row) == KEYS
        and all(isinstance(row[k], str) and row[k].strip() for k in KEYS)
        and row["kind"] in FILES[name]
        and row["expect"] in {"fire", "hold"}
        and row["set"] in {"main", "reworded"}
    )


def load(raw: Path, name: str) -> tuple[list[dict[str, Any]], Counter[str]]:
    rows: list[dict[str, Any]] = []
    drops: Counter[str] = Counter()
    seen: set[tuple[str, str]] = set()
    ids: set[str] = set()
    for path in sorted(raw.glob(f"{name}-*.jsonl")):
        agent = path.stem.rsplit("-", 1)[1]
        for line in path.read_text(encoding="utf-8").splitlines():
            if not line.strip():
                continue
            try:
                row = json.loads(line)
            except json.JSONDecodeError:
                drops["json"] += 1
                continue
            if not valid(row, name):
                drops["schema"] += 1
                continue
            key = (row["claim"].strip(), row["evidence"].strip())
            if key in seen or row["id"] in ids:
                drops["duplicate"] += 1
                continue
            seen.add(key)
            ids.add(row["id"])
            rows.append({**row, "agent": agent})
    return rows, drops


def clusters(rows: list[dict[str, Any]]) -> list[int]:
    parent = list(range(len(rows)))

    def find(i: int) -> int:
        while parent[i] != i:
            parent[i] = parent[parent[i]]
            i = parent[i]
        return i

    stems = [reduced(r["claim"]) for r in rows]
    for i in range(len(rows)):
        for j in range(i + 1, len(rows)):
            same_template = rows[i]["agent"] == rows[j]["agent"] and rows[i]["group"] == rows[j]["group"]
            if same_template or jaccard(stems[i], stems[j]) >= JACCARD:
                parent[find(i)] = find(j)
    return [find(i) for i in range(len(rows))]


def half(cluster_id: str, seed: int = SEED) -> str:
    digest = hashlib.sha256(f"{seed}:{cluster_id}".encode()).digest()
    return "dev" if int.from_bytes(digest[:8], "big") / 2**64 < DEV_SHARE else "test"


def split(rows: list[dict[str, Any]], seed: int = SEED) -> list[dict[str, Any]]:
    main = [r for r in rows if r["set"] == "main"]
    roots = clusters(main)
    smallest: dict[int, str] = {}
    for root, row in zip(roots, main, strict=True):
        smallest[root] = min(smallest.get(root, row["id"]), row["id"])
    out = [
        {**row, "cluster": smallest[root], "split": half(smallest[root], seed)}
        for root, row in zip(roots, main, strict=True)
    ]
    out += [{**r, "cluster": r["id"], "split": "reworded"} for r in rows if r["set"] == "reworded"]
    return sorted(out, key=lambda r: r["id"])


def build(raw: Path, out_dir: Path, seed: int = SEED) -> dict[str, Any]:
    report: dict[str, Any] = {"seed": seed, "dev_share": DEV_SHARE, "jaccard": JACCARD, "files": {}}
    for name in FILES:
        rows, drops = load(raw, name)
        items = split(rows, seed)
        path = out_dir / f"{name}.jsonl"
        text = "".join(json.dumps(r, ensure_ascii=False, sort_keys=True) + "\n" for r in items)
        path.write_text(text, encoding="utf-8", newline="\n")
        counts = Counter(f"{r['split']}/{r['kind']}/{r['expect']}" for r in items)
        report["files"][name] = {
            "sha256": hashlib.sha256(text.encode()).hexdigest(),
            "items": len(items),
            "drops": dict(drops),
            "clusters": len({r["cluster"] for r in items if r["split"] != "reworded"}),
            "counts": dict(sorted(counts.items())),
        }
    return report
