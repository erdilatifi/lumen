import re
import time
from collections.abc import Callable
from dataclasses import dataclass
from datetime import date, timedelta
from pathlib import Path
from typing import Any

from lumen_lab.client import Lumen

HEADING = re.compile(r"^## \[(\d+\.\d+\.\d+)\]\([^)]*\) - (\d{4}-\d{2}-\d{2})\s*$", re.M)
ISSUE = re.compile(r"\s*\(\[#\d+\]\([^)]*\)\)")
LINK = re.compile(r"\[([^\]]+)\]\([^)]*\)")
CUTOFFS = (1, 5)
LATEST = "What changed in the latest rmcp release?"


@dataclass(frozen=True)
class Release:
    version: str
    day: str
    body: str
    until: str | None = None

    @property
    def uri(self) -> str:
        return f"rmcp-{self.version}.md"


@dataclass(frozen=True)
class Question:
    family: str
    text: str
    at: str
    gold: str


def version_key(version: str) -> tuple[int, ...]:
    return tuple(int(p) for p in version.split("."))


def releases(changelog: str) -> list[Release]:
    marks = list(HEADING.finditer(changelog))
    found = []
    for i, m in enumerate(marks):
        end = marks[i + 1].start() if i + 1 < len(marks) else len(changelog)
        body = LINK.sub(r"\1", ISSUE.sub("", changelog[m.end() : end].strip()))
        if body:
            found.append((m.group(2), version_key(m.group(1)), m.group(1), body))
    found.sort()
    days = [f[0] for f in found]
    return [
        Release(version, day, body, next((d for d in days[i + 1 :] if d > day), None))
        for i, (day, _, version, body) in enumerate(found)
    ]


def document(release: Release, previous: Release | None) -> str:
    front = ["---", f"valid_from: {release.day}"]
    if release.until:
        front.append(f"valid_until: {release.until}")
    if previous:
        front.append(f"supersedes: releases/{previous.uri}")
    front.append("---")
    heading = f"# rmcp {release.version}\n\n## [{release.version}] - {release.day}"
    return "\n".join(front) + f"\n{heading}\n\n{release.body}\n"


def write_corpus(found: list[Release], out: Path) -> Path:
    folder = out / "releases"
    folder.mkdir(parents=True, exist_ok=True)
    for i, r in enumerate(found):
        text = document(r, found[i - 1] if i else None)
        (folder / r.uri).write_text(text, encoding="utf-8", newline="\n")
    return folder


def valid_at(found: list[Release], day: str) -> Release | None:
    started = [r for r in found if r.day <= day]
    return started[-1] if started else None


def questions(found: list[Release]) -> list[Question]:
    named = [Question("named", f"What changed in rmcp {r.version}?", r.day, r.uri) for r in found]
    dated = []
    for r in found:
        if r.until is None or valid_at(found, r.day) != r:
            continue
        start, end = date.fromisoformat(r.day), date.fromisoformat(r.until)
        middle = (start + timedelta(days=(end - start).days // 2)).isoformat()
        dated.append(Question("dated", f"What changed in the latest rmcp release as of {middle}?", middle, r.uri))
    return named + dated


def stale_share(uris: list[str], found: list[Release], day: str) -> float | None:
    current = valid_at(found, day)
    return sum(u != (current.uri if current else None) for u in uris) / len(uris) if uris else None


def judge(result: dict[str, Any], q: Question, found: list[Release]) -> dict[str, Any]:
    uris = [h["document_uri"].replace("\\", "/").rsplit("/", 1)[-1] for h in result["hits"]]
    row: dict[str, Any] = {"family": q.family, "question": q.text, "gold": q.gold, "hits": len(uris)}
    for k in CUTOFFS:
        row[f"recall@{k}"] = q.gold in uris[:k]
        row[f"stale@{k}"] = stale_share(uris[:k], found, q.at)
    return row


def ask(client: Lumen, collection: str, found: list[Release], k: int = 5) -> list[dict[str, Any]]:
    rows = []
    for q in questions(found):
        for temporal in (True, False):
            result = client.retrieve(collection, q.text, k=k, temporal=temporal)
            rows.append({**judge(result, q, found), "temporal": temporal})
    return rows


def wait(client: Lumen, job: dict[str, Any], poll: float = 0.2) -> dict[str, Any]:
    while job["status"] not in ("succeeded", "failed", "cancelled", "interrupted"):
        time.sleep(poll)
        job = client.get(f"/v1/jobs/{job['id']}")
    if job["status"] != "succeeded":
        raise RuntimeError(f"ingest job {job['id']} {job['status']}: {job.get('message')}")
    return job


def latest_page(release: Release) -> str:
    return f"# Latest rmcp release\n\nThe latest rmcp release is {release.version}.\n\n{release.body}\n"


def replay(
    client: Lumen,
    collection: str,
    found: list[Release],
    folder: Path,
    progress: Callable[[int, int], None] = lambda done, total: None,
) -> list[dict[str, Any]]:
    folder.mkdir(parents=True, exist_ok=True)
    page = folder / "LATEST.md"
    stamps = []
    for i, r in enumerate(found):
        page.write_text(latest_page(r), encoding="utf-8", newline="\n")
        job = wait(client, client.post(f"/v1/collections/{collection}/ingest", {"source": str(folder)}))
        stamps.append((r, job["updated_at"]))
        time.sleep(0.05)
        progress(i + 1, len(found))
    rows = []
    for r, at in stamps:
        as_of = time.strftime("%Y-%m-%dT%H:%M:%S", time.gmtime(at / 1000)) + f".{at % 1000:03d}Z"
        result = client.retrieve(collection, LATEST, k=1, as_of=as_of)
        rows.append({"version": r.version, "as_of": as_of, "replayed": shows(result, r)})
    rows.append(
        {
            "version": found[-1].version,
            "as_of": None,
            "replayed": shows(client.retrieve(collection, LATEST, k=1), found[-1]),
        }
    )
    return rows


def shows(result: dict[str, Any], release: Release) -> bool:
    hits = result["hits"]
    return bool(hits) and f"is {release.version}." in hits[0]["chunk"]["text"]


def mean_of(values: list[Any]) -> float:
    present = [float(v) for v in values if v is not None]
    return sum(present) / len(present) if present else float("nan")


def table(rows: list[dict[str, Any]]) -> str:
    head = ("Questions", "Temporal", "n", "Recall@1", "Recall@5", "Stale@1", "Stale@5", "Mean hits")
    lines = ["| " + " | ".join(head) + " |", "|" + " --- |" * len(head)]
    for family in sorted({r["family"] for r in rows}, reverse=True):
        for temporal in (True, False):
            group = [r for r in rows if r["family"] == family and r["temporal"] == temporal]
            n = len(group)
            mean = {
                key: mean_of([r[key] for r in group]) for key in ("recall@1", "recall@5", "stale@1", "stale@5", "hits")
            }
            lines.append(
                f"| {family} | {'on' if temporal else 'off'} | {n} | {mean['recall@1']:.1%} | {mean['recall@5']:.1%} | "
                f"{mean['stale@1']:.1%} | {mean['stale@5']:.1%} | {mean['hits']:.1f} |"
            )
    return "\n".join(lines)
