import hashlib
import json
import random
import re
import subprocess
import urllib.request
from collections import Counter
from collections.abc import Iterator, Mapping, Sequence
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import Any

from lumen_lab.anchor import normalize, occurrences
from lumen_lab.corpora import matches
from lumen_lab.paths import ROOT

SEED = 20261120
PER_KIND = 150
BLOCK = (40, 1500)
SENTENCE = (30, 400)
RENAME_JACCARD = 0.5
HISTORY = ROOT / "data" / "corpora" / ".history"
RELEASES_URL = "https://raw.githubusercontent.com/rust-lang/rust/{tag}/RELEASES.md"
FENCE = re.compile(r"^\s*(```|~~~)")
SENTENCE_END = re.compile(r"[.!?]\s+")


@dataclass(frozen=True)
class Source:
    name: str
    git_dir: str | None
    snapshots: tuple[str, ...]
    include: tuple[str, ...]
    exclude: tuple[str, ...] = ()


SOURCES = (
    Source(
        "rust-book",
        "rust-book.git",
        (
            "a786ec4a2b602c3d8d3a0693711814b0a7d657a1",
            "44b246efd4044f6f3d6340745c40aaa93160e9b7",
            "f660f341887c8bbcd6c24fbfdf5d2a262f523965",
            "2771df165f092a4fbb9f46b5b2e7450f19010adb",
        ),
        ("src/**/*.md",),
        ("src/SUMMARY.md",),
    ),
    Source(
        "rust-reference",
        "rust-reference.git",
        (
            "8947db0c1ee35c2e7b608a258e58fd68e51069b3",
            "604e6826fa0169aab03f60c4093f8c4fa32948fe",
            "e122eefff3fef362eb7e0c08fb7ffbf5f9461905",
            "bcd62f35e8bf480ec5b0fa569b6d12ea5924030c",
        ),
        ("src/**/*.md",),
        ("src/SUMMARY.md",),
    ),
    Source(
        "rmcp",
        "rmcp.git",
        (
            "afb8a905e54b87c69e880f9377cfe8424aa6f13b",
            "04e0590652d029e2cdfadee6f4c7255280dfba0e",
            "fffe138ec424e2e9e21781c7b3878405994a6082",
            "c644b75aafa0a437e5d814b5672d82ed6b4899ca",
        ),
        (
            "README.md",
            "docs/**/*.md",
            "crates/rmcp/src/**/*.rs",
            "crates/rmcp/README.md",
            "examples/**/*.rs",
            "examples/**/*.md",
        ),
    ),
    Source("rust-releases", None, ("1.90.0", "1.95.0", "1.100.0"), ("RELEASES.md",)),
)


@dataclass(frozen=True)
class Unit:
    path: str
    kind: str
    start: int
    end: int


def git(git_dir: Path, *args: str, stdin: bytes | None = None) -> bytes:
    return subprocess.run(
        ["git", "--git-dir", str(git_dir), *args], input=stdin, capture_output=True, check=True
    ).stdout


def read_blobs(git_dir: Path, oids: Sequence[str]) -> list[bytes]:
    out = git(git_dir, "cat-file", "--batch", stdin="".join(f"{o}\n" for o in oids).encode())
    blobs, at = [], 0
    for _ in oids:
        header_end = out.index(b"\n", at)
        size = int(out[at:header_end].split()[2])
        blobs.append(out[header_end + 1 : header_end + 1 + size])
        at = header_end + 1 + size + 1
    return blobs


def prefetch(git_dir: Path, commit: str, oids: Sequence[str]) -> None:
    listed = git(git_dir, "rev-list", "--objects", "--missing=print", commit).decode().splitlines()
    missing = {line[1:] for line in listed if line.startswith("?")}
    needed = [o for o in oids if o in missing]
    if needed:
        git(
            git_dir,
            "-c",
            "fetch.negotiationAlgorithm=noop",
            "fetch",
            "origin",
            "--no-tags",
            "--no-write-fetch-head",
            "--recurse-submodules=no",
            "--filter=blob:none",
            "--stdin",
            stdin="".join(f"{o}\n" for o in needed).encode(),
        )


def git_snapshot(git_dir: Path, commit: str, source: Source) -> dict[str, str]:
    entries = [line.split("\t", 1) for line in git(git_dir, "ls-tree", "-r", commit).decode().splitlines()]
    wanted = [
        (meta.split()[2], path) for meta, path in entries if matches(path, list(source.include), list(source.exclude))
    ]
    prefetch(git_dir, commit, [oid for oid, _ in wanted])
    blobs = read_blobs(git_dir, [oid for oid, _ in wanted])
    return {path: normalize(blob.decode("utf-8")) for (_, path), blob in zip(wanted, blobs, strict=True)}


def release_notes(tag: str, cache: Path) -> tuple[dict[str, str], str]:
    path = cache / f"RELEASES-{tag}.md"
    if not path.exists():
        cache.mkdir(parents=True, exist_ok=True)
        with urllib.request.urlopen(RELEASES_URL.format(tag=tag), timeout=60) as response:
            path.write_bytes(response.read())
    raw = path.read_bytes()
    return {"RELEASES.md": normalize(raw.decode("utf-8"))}, hashlib.sha256(raw).hexdigest()


def snapshot(source: Source, ref: str, history: Path = HISTORY) -> tuple[dict[str, str], str]:
    if source.git_dir is None:
        return release_notes(ref, history / "releases")
    files = git_snapshot(history / source.git_dir, ref, source)
    digest = hashlib.sha256(json.dumps(files, sort_keys=True).encode()).hexdigest()
    return files, digest


def line_set(text: str) -> set[str]:
    return {line.strip() for line in text.splitlines() if line.strip()}


def jaccard(a: set[str], b: set[str]) -> float:
    return len(a & b) / len(a | b) if a | b else 0.0


def match_files(old: Mapping[str, str], new: Mapping[str, str]) -> dict[str, str | None]:
    added = {path: line_set(new[path]) for path in sorted(set(new) - set(old))}
    found: dict[str, str | None] = {}
    for path in sorted(old):
        if path in new:
            found[path] = path
            continue
        lines = line_set(old[path])
        score, best = max(((jaccard(lines, other), p) for p, other in added.items()), default=(0.0, None))
        found[path] = best if best is not None and score >= RENAME_JACCARD else None
        if found[path] is not None:
            added.pop(best or "")
    return found


def block_ranges(text: str) -> Iterator[tuple[int, int, bool]]:
    at, start, end, code, fenced = 0, -1, -1, False, False
    for line in text.splitlines(keepends=True):
        marker = bool(FENCE.match(line))
        if line.strip():
            if start < 0:
                start, code = at, False
            end = at + len(line.rstrip("\r\n"))
            code = code or fenced or marker
        elif start >= 0:
            yield start, end, code or fenced
            start = -1
        fenced = fenced != marker
        at += len(line)
    if start >= 0:
        yield start, end, code


def trimmed(text: str, start: int, end: int) -> tuple[int, int]:
    piece = text[start:end]
    lead = len(piece) - len(piece.lstrip())
    return start + lead, start + len(piece.rstrip())


def sentence_ranges(text: str, start: int, end: int) -> Iterator[tuple[int, int]]:
    at = start
    for m in SENTENCE_END.finditer(text, start, end):
        yield trimmed(text, at, m.start() + 1)
        at = m.end()
    if at < end:
        yield trimmed(text, at, end)


def units(path: str, text: str) -> list[Unit]:
    found = []
    for start, end, code in block_ranges(text):
        if BLOCK[0] <= end - start <= BLOCK[1]:
            found.append(Unit(path, "block", start, end))
        if not code:
            found.extend(
                Unit(path, "sentence", s, e)
                for s, e in sentence_ranges(text, start, end)
                if SENTENCE[0] <= e - s <= SENTENCE[1]
            )
    return found


def sample(pool: Sequence[Unit], pair: str, kind: str, k: int = PER_KIND, seed: int = SEED) -> list[Unit]:
    ordered = sorted((u for u in pool if u.kind == kind), key=lambda u: (u.path, u.start, u.end))
    return sorted(
        random.Random(f"{seed}/{pair}/{kind}").sample(ordered, min(k, len(ordered))), key=lambda u: (u.path, u.start)
    )


def stratum(old: str, new: str | None, text: str) -> tuple[str, list[int] | None]:
    if new is None:
        return "T4", None
    in_new = occurrences(new, text)
    if old == new:
        return "T0", None
    if not in_new:
        return "T3", None
    if len(in_new) == 1 and len(occurrences(old, text)) == 1:
        return "T1", [in_new[0], in_new[0] + len(text)]
    return "T2", None


def truth(stratum_name: str, start: int, end: int, found: list[int] | None) -> dict[str, Any] | None:
    if stratum_name == "T0":
        return {"class": "exact", "span": [start, end]}
    if stratum_name == "T1" and found is not None:
        return {"class": "exact" if found[0] == start else "moved", "span": found}
    return None


def pair_rows(
    source: Source, index: int, old: Mapping[str, str], new: Mapping[str, str]
) -> tuple[dict[str, Any], list[dict[str, Any]], list[dict[str, Any]]]:
    pair = f"{source.name}/{source.snapshots[index][:12]}..{source.snapshots[index + 1][:12]}"
    paths = match_files(old, new)
    pool = [u for path in sorted(old) for u in units(path, old[path])]
    chosen = sample(pool, pair, "block") + sample(pool, pair, "sentence")
    spans: list[dict[str, Any]] = []
    documents: dict[str, dict[str, Any]] = {}
    for n, unit in enumerate(chosen):
        target = paths[unit.path]
        text = old[unit.path][unit.start : unit.end]
        name, found = stratum(old[unit.path], new[target] if target else None, text)
        spans.append(
            {
                "id": f"{pair}#{n}",
                "pair": pair,
                "source": source.name,
                "path": unit.path,
                "new_path": target,
                "kind": unit.kind,
                "start": unit.start,
                "end": unit.end,
                "text": text,
                "stratum": name,
                "truth": truth(name, unit.start, unit.end, found),
            }
        )
        if target:
            doc = documents.setdefault(
                unit.path, {"id": f"{pair}:{unit.path}", "old": old[unit.path], "new": new[target], "spans": []}
            )
            doc["spans"].append([unit.start, unit.end])
    summary = {
        "pair": pair,
        "source": source.name,
        "old": source.snapshots[index],
        "new": source.snapshots[index + 1],
        "files_old": len(old),
        "files_new": len(new),
        "files_identical": sum(1 for p, q in paths.items() if q and old[p] == new[q]),
        "renames": sum(1 for p, q in paths.items() if q and q != p),
        "files_without_successor": sum(1 for q in paths.values() if q is None),
        "units": dict(Counter(u.kind for u in pool)),
        "strata": dict(Counter(s["stratum"] for s in spans)),
    }
    return summary, spans, list(documents.values())


def build(out: Path, sources: Sequence[Source] = SOURCES, history: Path = HISTORY) -> dict[str, Any]:
    out.mkdir(parents=True, exist_ok=True)
    manifest: dict[str, Any] = {"seed": SEED, "per_kind": PER_KIND, "snapshots": {}, "pairs": []}
    with (
        (out / "spans.jsonl").open("w", encoding="utf-8") as spans_file,
        (out / "pairs.jsonl").open("w", encoding="utf-8") as pairs_file,
    ):
        for source in sources:
            texts = []
            for ref in source.snapshots:
                files, digest = snapshot(source, ref, history)
                manifest["snapshots"][f"{source.name}@{ref}"] = {"files": len(files), "sha256": digest}
                texts.append(files)
            for i in range(len(texts) - 1):
                summary, spans, documents = pair_rows(source, i, texts[i], texts[i + 1])
                manifest["pairs"].append(summary)
                spans_file.writelines(json.dumps(s, ensure_ascii=False) + "\n" for s in spans)
                pairs_file.writelines(json.dumps(d, ensure_ascii=False) + "\n" for d in documents)
    manifest["sources"] = [asdict(s) for s in sources]
    (out / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    return manifest
