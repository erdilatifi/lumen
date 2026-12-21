import glob
import json
import os
import random
import tempfile
import threading
import time
from collections.abc import Mapping, Sequence
from pathlib import Path
from typing import Any

from lumen_lab import memcap
from lumen_lab.capeval import common, devtext, h2h_adapter, rivals
from lumen_lab.learnsim.data import DEFAULT_SHARDS, Claim
from lumen_lab.paths import ROOT

RIVALS = tuple(name for name, _ in (*h2h_adapter.STATIC, *h2h_adapter.LEARNED))
ITEMS_FILE = "CAPEVAL_ITEMS_FILE"
SAMPLE_SECONDS = 0.1
REPORT_SECONDS = 60.0
MIB = 2**20
WORDS = (
    "the of and a to in is was that for it with as his on be at by had not are but from or have an they which one "
    "you were all her she there would their we him been has when who will no more if out so up said what its about "
    "than into them can only other time new some could these two may first then do any like my now over such our man "
    "council report river station market budget transport measured committee southern harvest engineer published "
    "evidence temperature government hospital agreement population museum language electric chemical analysis"
).split()
SYLLABLES = "ba ce di fo gu ka le mi no pu ra se ti vo xu za bren clor dast frim glon quev strand threx".split()

Lengths = dict[tuple[str, int], tuple[int, int]]


def recorded_lengths() -> Lengths:
    out: Lengths = {}
    for path in sorted(glob.glob(str(ROOT / DEFAULT_SHARDS / "*.json"))):
        shard = json.loads(Path(path).read_text(encoding="utf-8"))
        if shard["split"] != "dev":
            raise ValueError(f"lengths come from dev shards only: {path} is {shard['split']}")
        for record in shard["records"]:
            out[(shard["subset"], record["i"])] = (record["doc_chars"], record["claim_chars"])
    return out


def word(rng: random.Random) -> str:
    kind = rng.random()
    if kind < 0.6:
        return rng.choice(WORDS)
    if kind < 0.85:
        return "".join(rng.choice(SYLLABLES) for _ in range(rng.randint(2, 4)))
    return str(rng.randint(10, 99999))


def prose(chars: int, rng: random.Random, sentences: bool = True) -> str:
    parts: list[str] = []
    size = 0
    while size <= chars:
        sentence = " ".join(word(rng) for _ in range(rng.randint(8, 24))).capitalize()
        parts.append(sentence + (". " if sentences else " "))
        size += len(parts[-1])
    cut = "".join(parts)[: max(0, chars - 1)]
    return (cut + ".") if chars else ""


def synthetic(pool: Mapping[str, Sequence[Claim]]) -> devtext.Text:
    lengths = recorded_lengths()
    out: devtext.Text = {}
    for name, claims in pool.items():
        for claim in claims:
            doc, said = lengths[(name, claim.index)]
            rng = random.Random(f"memfit:{name}:{claim.index}")
            out[(name, claim.index)] = (prose(doc, rng), prose(said, rng, False))
    return out


def held_bytes(folder: Path) -> int:
    stat = dict(line.split() for line in (folder / "memory.stat").read_text().splitlines())
    current = int((folder / "memory.current").read_text())
    return max(0, current - int(stat["active_file"]) - int(stat["inactive_file"]))


class Sampler:
    def __init__(self, name: str, items: Path, folder: Path | None) -> None:
        self.name = name
        self.items = items
        self.folder = folder
        self.peak = 0
        self.started = time.monotonic()
        self.stopped = threading.Event()
        self.thread = threading.Thread(target=self.watch, daemon=True)

    def __enter__(self) -> "Sampler":
        self.thread.start()
        return self

    def __exit__(self, *_: object) -> None:
        self.stopped.set()
        self.thread.join()
        self.sample()

    def sample(self) -> None:
        if self.folder is not None:
            self.peak = max(self.peak, held_bytes(self.folder))

    def progress(self) -> str:
        try:
            return self.items.read_text(encoding="utf-8") or "none"
        except OSError:
            return "none"

    def watch(self) -> None:
        reported = self.started
        while not self.stopped.wait(SAMPLE_SECONDS):
            self.sample()
            now = time.monotonic()
            if now - reported >= REPORT_SECONDS:
                reported = now
                print(
                    f"[memfit {self.name}] progress={self.progress()} peak_held_mib={self.peak / MIB:.0f} "
                    f"elapsed={common.clock(now - self.started)}",
                    flush=True,
                )


def run(name: str, binary: str, runners: dict[str, rivals.Rival] | None = None) -> dict[str, Any]:
    if name not in RIVALS:
        raise ValueError(f"no memory run for {name}; choose from {', '.join(RIVALS)}")
    before = memcap.oom_kills()
    started = time.monotonic()
    provenance = common.Provenance(f"memory-{name}")
    value: dict[str, Any] = {"status": "ok"}
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
        items = Path(tmp) / "items.txt"
        os.environ[ITEMS_FILE] = str(items)
        try:
            with Sampler(name, items, memcap.scope()) as sampler:
                h2h_adapter.fill_shard(
                    name,
                    binary,
                    Path(tmp),
                    False,
                    runners or {g: rivals.Rival(g) for g in ("classic", "checkers", "lettuce", "align", "finetune")},
                    value,
                    provenance,
                    [],
                    synthetic,
                )
        except memcap.OverBudget:
            value = {"status": "not run (budget)", "rows": value.get("rows", 0)}
        finally:
            del os.environ[ITEMS_FILE]
        progress = sampler.progress()
    provenance.progress.finish()
    after = memcap.oom_kills()
    scope = common.scope_peak_bytes()
    return {
        "shard": name,
        "status": value["status"],
        "items": len(value.pop("preds", ())),
        "of": value["rows"],
        "progress": progress,
        "peak_held_mib": round(sampler.peak / MIB),
        "peak_with_file_cache_mib": None if scope is None else round(scope / MIB),
        "largest_process_mib": (common.peak_rss_mb() or {}).get("largest_child"),
        "seconds": round(time.monotonic() - started),
        "oom_kills": None if before is None or after is None else after - before,
    }


def complete(found: Mapping[str, Any]) -> bool:
    return found["status"] == "ok" and found["items"] == found["of"] > 0 and not found["oom_kills"]
