import json
import re
import urllib.request

FLOOR_URL = "https://raw.githubusercontent.com/erdilatifi/lumen/068d8670664450ecc60d8436cdcfcc54c53e9896/benchmarks/labels/"
FLOOR_FILES = ("claims-swaps.jsonl", "claims-human-adjudicated.jsonl")
SHINGLE = 8
NEAR = 0.8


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
