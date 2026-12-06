import hashlib
import json
import os
import re
import subprocess
import tempfile
from collections import Counter
from collections.abc import Sequence
from pathlib import Path
from typing import Any

from lumen_lab import reference, stats

SEED = 20261123
DEV_SHARE = 0.3
JACCARD = 0.6
FILES = {"numbers": ("number", "unit"), "dates": ("date", "version"), "identifiers": ("identifier", "entity")}
KEYS = {"id", "group", "kind", "set", "claim", "evidence", "expect", "note"}
TARGET = 0.8
PINNED = ("crates/lumen-verify/src/typed.rs", "crates/lumen-verify/src/check.rs", "crates/lumen-cli/src/bench.rs")
READ = ("test", "reworded")


class Dirty(Exception):
    pass


class AlreadyRead(Exception):
    pass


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


def pin(root: Path) -> str:
    dirty = reference.git(root, "status", "--porcelain", "--", *PINNED)
    if dirty.strip():
        raise Dirty(f"guard code has uncommitted changes: {dirty.strip()}")
    return reference.git(root, "rev-parse", "HEAD").strip()


def held_out(label_dir: Path) -> list[dict[str, Any]]:
    rows = [r for name in FILES for r in reference.read_jsonl(label_dir / f"{name}.jsonl")]
    return [r for r in rows if r["split"] in READ]


def run_guards(lumen: Path, rows: Sequence[dict[str, Any]]) -> dict[str, str | None]:
    with tempfile.TemporaryDirectory() as tmp:
        source, out = Path(tmp) / "items.jsonl", Path(tmp) / "fired.jsonl"
        items = ({"id": r["id"], "claim": r["claim"], "evidence": r["evidence"]} for r in rows)
        source.write_bytes(reference.jsonl(items))
        env = {**os.environ, "LUMEN_DATA_DIR": str(Path(tmp) / "data")}
        subprocess.run(
            [str(lumen), "lab", "guards", str(source), "--out", str(out)], env=env, capture_output=True, check=True
        )
        fired = {str(r["id"]): r["fired"] for r in reference.read_jsonl(out)}
    if len(fired) != len(rows):
        raise reference.DataError(f"{len(rows)} items gave {len(fired)} rows")
    return fired


def rate(k: int, n: int) -> dict[str, Any]:
    low, high = stats.clopper_pearson(k, n)
    return {"k": k, "n": n, "rate": k / n if n else None, "ci95": [low, high]}


def summary(rows: Sequence[dict[str, Any]], fired: dict[str, str | None]) -> dict[str, Any]:
    kinds = [k for pair in FILES.values() for k in pair]
    body: dict[str, Any] = {"kinds": {}, "reworded": {}, "misses": []}
    for kind in kinds:
        main = [r for r in rows if r["kind"] == kind and r["split"] == "test"]
        fires = [r for r in main if r["expect"] == "fire"]
        holds = [r for r in main if r["expect"] == "hold"]
        fire = rate(sum(fired[r["id"]] is not None for r in fires), len(fires))
        hold = rate(sum(fired[r["id"]] is None for r in holds), len(holds))
        own = sum(fired[r["id"]] == kind for r in fires)
        passed = fire["ci95"][0] >= TARGET and hold["ci95"][0] >= TARGET
        body["kinds"][kind] = {"fire": fire, "hold": hold, "own_kind_fires": own, "ships": passed}
        reworded = [r for r in rows if r["kind"] == kind and r["split"] == "reworded"]
        body["reworded"][kind] = {
            "label_type": "exploratory",
            "held": rate(sum(fired[r["id"]] is None for r in reworded), len(reworded)),
        }
        body["misses"] += [
            {"id": r["id"], "kind": kind, "expect": r["expect"], "fired": fired[r["id"]]}
            for r in main
            if (fired[r["id"]] is not None) != (r["expect"] == "fire")
        ]
    return body


def check(root: Path, lumen: Path, label_dir: Path, out: Path) -> dict[str, Any]:
    target = out / "guards-check.json"
    if target.exists():
        raise AlreadyRead(f"{target} exists: the test half is read once; a later read is exploratory")
    commit = pin(root)
    rows = held_out(label_dir)
    body = {
        "label_type": "measured",
        "commit": commit,
        "target_lower_bound": TARGET,
        "files": {n: hashlib.sha256((label_dir / f"{n}.jsonl").read_bytes()).hexdigest() for n in FILES},
        **summary(rows, run_guards(lumen, rows)),
    }
    target.write_text(json.dumps(body, indent=1) + "\n", encoding="utf-8", newline="\n")
    (out / "guards-check.md").write_text(markdown(body), encoding="utf-8", newline="\n")
    return body


def percent(value: float) -> str:
    return f"{100 * value:.1f}%"


def cell(r: dict[str, Any]) -> str:
    low, high = r["ci95"]
    return f"{r['k']}/{r['n']} [{percent(low)}, {percent(high)}]"


def markdown(body: dict[str, Any]) -> str:
    lines = [
        "# Typed-guard check sets, test half",
        "",
        f"Measured once at commit `{body['commit']}`. Rates with two-sided 95% Clopper-Pearson intervals; "
        f"a kind ships when both lower bounds are at least {percent(body['target_lower_bound'])}.",
        "",
        "| Kind | Fires on firing items | Holds on holding items | Fired as its own kind | Ships |",
        "| --- | --- | --- | --- | --- |",
    ]
    for kind, r in body["kinds"].items():
        ships = "yes" if r["ships"] else "no"
        lines.append(f"| {kind} | {cell(r['fire'])} | {cell(r['hold'])} | {r['own_kind_fires']} | {ships} |")
    lines += ["", "Reworded firing items (exploratory; expected to hold by the 60% overlap rule):", ""]
    lines += ["| Kind | Held |", "| --- | --- |"]
    lines += [f"| {kind} | {cell(r['held'])} |" for kind, r in body["reworded"].items()]
    lines += ["", f"Misses: {len(body['misses'])}, listed in `guards-check.json`.", ""]
    return "\n".join(lines)
