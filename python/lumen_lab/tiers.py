import hashlib
import json
import secrets
import time
from collections import defaultdict
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import Any

from lumen_lab import stats
from lumen_lab.paths import ROOT

DEV = "dev"
CONFIRM = "confirm"
SEALED = "sealed"
TIERS = (DEV, CONFIRM, SEALED)
SPLITS = ROOT / "benchmarks" / "splits"
MAX_SEALED_READS = 2
MAX_SHARE = 0.3
OVERFILL = 0.1


class ReadRefused(Exception):
    pass


@dataclass(frozen=True)
class Manifest:
    name: str
    salt: str
    sigma: float
    delta: float
    needed: int
    created_at: int
    cases: dict[str, list[str]]
    hashes: dict[str, str]

    def tier_of(self, case_id: str) -> str | None:
        return next((t for t, ids in self.cases.items() if case_id in ids), None)


def answerable(case: dict[str, Any]) -> bool:
    return bool(case.get("gold_spans"))


def groups(cases: list[dict[str, Any]]) -> dict[str, list[dict[str, Any]]]:
    parent: dict[str, str] = {}

    def root(x: str) -> str:
        while parent.setdefault(x, x) != x:
            parent[x] = parent[parent[x]]
            x = parent[x]
        return x

    keys = []
    for case in cases:
        docs = sorted({s["document_id"] for s in case.get("gold_spans") or []}) or [f"case:{case['id']}"]
        for d in docs[1:]:
            parent[root(d)] = root(docs[0])
        keys.append(docs[0])
    out: dict[str, list[dict[str, Any]]] = defaultdict(list)
    for case, key in zip(cases, keys, strict=True):
        out[root(key)].append(case)
    return dict(out)


def fingerprint(cases: list[dict[str, Any]]) -> str:
    canonical = sorted(
        json.dumps({"id": c["id"], "question": c["question"], "gold_spans": c.get("gold_spans") or []}, sort_keys=True)
        for c in cases
    )
    return hashlib.sha256("\n".join(canonical).encode()).hexdigest()


def assign(cases: list[dict[str, Any]], needed: int, salt: str) -> dict[str, list[str]]:
    grouped = groups(cases)
    order = sorted(grouped, key=lambda g: hashlib.sha256(f"{salt}:{g}".encode()).hexdigest())
    target = min(needed, int(sum(map(answerable, cases)) * MAX_SHARE))
    slack = max(1, int(target * OVERFILL))
    out: dict[str, list[str]] = {t: [] for t in TIERS}
    filled = dict.fromkeys(TIERS, 0)
    for key in order:
        size = sum(map(answerable, grouped[key]))
        open_tiers = [t for t in (SEALED, CONFIRM) if filled[t] < target and filled[t] + size <= target + slack]
        tier = min(open_tiers, key=lambda t: filled[t], default=DEV)
        out[tier] += [c["id"] for c in grouped[key]]
        filled[tier] += size
    return out


def path(name: str) -> Path:
    return SPLITS / f"{name}.json"


def ledger(name: str) -> Path:
    return SPLITS / f"{name}.reads.jsonl"


def freeze(cases: list[dict[str, Any]], name: str, sigma: float, delta: float) -> Manifest:
    if path(name).exists():
        raise ReadRefused(f"split {name} is already frozen; freeze a new generation instead")
    salt = secrets.token_hex(8)
    needed = stats.needed(sigma, delta)
    assigned = assign(cases, needed, salt)
    by_id = {c["id"]: c for c in cases}
    hashes = {t: fingerprint([by_id[i] for i in ids]) for t, ids in assigned.items()}
    manifest = Manifest(name, salt, sigma, delta, needed, int(time.time()), assigned, hashes)
    SPLITS.mkdir(parents=True, exist_ok=True)
    path(name).write_text(json.dumps(asdict(manifest), indent=1) + "\n", encoding="utf-8")
    return manifest


def load(name: str) -> Manifest:
    if not path(name).exists():
        raise ReadRefused(f"split {name} is not frozen; run split-freeze first")
    return Manifest(**json.loads(path(name).read_text(encoding="utf-8")))


def reads(name: str) -> list[dict[str, Any]]:
    file = ledger(name)
    if not file.exists():
        return []
    return [json.loads(line) for line in file.read_text(encoding="utf-8").splitlines() if line.strip()]


def check(name: str, tier: str, candidate: str | None, milestone: str | None) -> None:
    past = [r for r in reads(name) if r["tier"] == tier]
    if tier == CONFIRM:
        if not candidate:
            raise ReadRefused("the confirmation tier is read once per candidate; name the candidate")
        if any(r["candidate"] == candidate for r in past):
            raise ReadRefused(f"candidate {candidate} already read the confirmation tier of {name}")
    if tier == SEALED:
        if not milestone:
            raise ReadRefused("the sealed tier is read once per milestone; name the milestone")
        if any(r["milestone"] == milestone for r in past):
            raise ReadRefused(f"milestone {milestone} already read the sealed tier of {name}")
        if len(past) >= MAX_SEALED_READS:
            raise ReadRefused(f"the sealed tier of {name} has been read {len(past)} times; freeze a new split")


def open_tier(
    name: str, tier: str, cases: list[dict[str, Any]], purpose: str, candidate: str | None, milestone: str | None
) -> list[dict[str, Any]]:
    manifest = load(name)
    by_id = {c["id"]: c for c in cases}
    missing = [i for i in manifest.cases[tier] if i not in by_id]
    if missing:
        raise ReadRefused(f"{len(missing)} {tier} cases of {name} are gone from the eval set")
    chosen = [by_id[i] for i in manifest.cases[tier]]
    if fingerprint(chosen) != manifest.hashes[tier]:
        raise ReadRefused(f"the {tier} tier of {name} changed since it was frozen")
    check(name, tier, candidate, milestone)
    entry = {"at": int(time.time()), "tier": tier, "purpose": purpose, "candidate": candidate, "milestone": milestone}
    with ledger(name).open("a", encoding="utf-8") as sink:
        sink.write(json.dumps(entry) + "\n")
    return [{**c, "tier": tier} for c in chosen]


def describe(manifest: Manifest, cases: list[dict[str, Any]]) -> str:
    by_id = {c["id"]: c for c in cases}
    lines = [
        f"split {manifest.name}: power analysis for delta {manifest.delta} at sigma {manifest.sigma} "
        f"needs {manifest.needed} answerable questions per tier (alpha {stats.ALPHA}, power {stats.POWER})"
    ]
    for tier in TIERS:
        ids = manifest.cases[tier]
        n = sum(answerable(by_id[i]) for i in ids)
        lines.append(
            f"  {tier}: {len(ids)} cases, {n} answerable, detectable effect {stats.detectable(manifest.sigma, n):.3f}"
        )
    return "\n".join(lines)
