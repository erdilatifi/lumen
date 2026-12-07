import ctypes
import hashlib
import json
import os
import platform
import subprocess
import sys
import time
from collections.abc import Iterable, Mapping
from pathlib import Path
from typing import Any

from lumen_lab import stats
from lumen_lab.client import Lumen
from lumen_lab.paths import ROOT, RUNS

OUTPUTS = (":!benchmarks", ":!docs")
FACTORS = ("dataset", "gold", "sources", "models", "config", "commit", "hardware", "seeds", "split")
HASHES = RUNS / "model-hashes.json"


class Mismatch(Exception):
    pass


def digest(value: Any) -> str:
    return hashlib.sha256(json.dumps(value, sort_keys=True, ensure_ascii=False).encode()).hexdigest()


def models_dir() -> Path:
    if found := os.environ.get("LUMEN_MODELS_DIR"):
        return Path(found)
    home = os.environ.get("USERPROFILE") or os.environ.get("HOME") or "."
    return Path(home) / ".cache" / "lumen" / "models"


def file_hash(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        while chunk := f.read(1 << 20):
            h.update(chunk)
    return h.hexdigest()


def model_hashes(ids: Iterable[str], cache: Path = HASHES) -> dict[str, str]:
    known = json.loads(cache.read_text(encoding="utf-8")) if cache.exists() else {}
    out = {}
    for model in sorted(set(ids)):
        path = models_dir() / model / "model.onnx"
        if not path.exists():
            out[model] = "missing"
            continue
        stat = path.stat()
        key = str(path)
        entry = known.get(key)
        if not entry or entry["size"] != stat.st_size or entry["mtime"] != stat.st_mtime:
            entry = {"size": stat.st_size, "mtime": stat.st_mtime, "sha256": file_hash(path)}
            known[key] = entry
        out[model] = entry["sha256"]
    cache.parent.mkdir(parents=True, exist_ok=True)
    cache.write_text(json.dumps(known, indent=2), encoding="utf-8")
    return out


def commit() -> str:
    def git(*args: str) -> str:
        return subprocess.run(["git", *args], cwd=ROOT, capture_output=True, text=True, check=True).stdout

    try:
        head = git("rev-parse", "HEAD").strip()
        diff = git("diff", "HEAD", "--", ".", *OUTPUTS)
        untracked = git("ls-files", "--others", "--exclude-standard", "--", ".", *OUTPUTS).splitlines()
    except (OSError, subprocess.CalledProcessError):
        return "unknown"
    if not diff and not untracked:
        return head
    state = [diff, *(f"{name}:{file_hash(ROOT / name)}" for name in sorted(untracked))]
    return f"{head}+dirty:{digest(state)[:16]}"


class MemoryStatus(ctypes.Structure):
    _fields_ = [("length", ctypes.c_ulong), ("load", ctypes.c_ulong)] + [
        (name, ctypes.c_ulonglong)
        for name in ("total", "free", "page", "page_free", "virtual", "virtual_free", "extended")
    ]


def memory_bytes() -> int:
    if sys.platform != "win32":
        return os.sysconf("SC_PAGE_SIZE") * os.sysconf("SC_PHYS_PAGES")
    status = MemoryStatus()
    status.length = ctypes.sizeof(MemoryStatus)
    return int(status.total) if ctypes.windll.kernel32.GlobalMemoryStatusEx(ctypes.byref(status)) else 0


def hardware() -> dict[str, Any]:
    memory = memory_bytes()
    return {
        "platform": platform.platform(),
        "machine": platform.machine(),
        "processor": platform.processor(),
        "cpus": os.cpu_count(),
        "memory_gb": round(memory / 2**30, 1),
        "python": platform.python_version(),
    }


def server_profile(client: Lumen) -> dict[str, Any] | None:
    try:
        system = client.get("/v1/system")
    except RuntimeError:
        return None
    return {"profile": system["profile"]["name"], "runtime": system["runtime"]}


def models_of(pipeline: Mapping[str, Any]) -> list[str]:
    found = [pipeline.get("embedder"), (pipeline.get("rerank") or {}).get("model")]
    found.append((pipeline.get("verify") or {}).get("model"))
    found.append((pipeline.get("verify") or {}).get("relevance_model"))
    return [m for m in found if isinstance(m, str)]


def dataset(cases: list[dict[str, Any]]) -> tuple[str, str]:
    questions = sorted((c["id"], c["question"], c.get("kind", "")) for c in cases)
    gold = sorted((c["id"], c.get("gold_spans") or []) for c in cases)
    return digest(questions), digest(gold)


def sources(client: Lumen, collection: str) -> dict[str, Any]:
    docs = client.get(f"/v1/collections/{collection}/documents")
    return {
        "documents": len(docs),
        "hash": digest(sorted((d["id"], d.get("revision", 1), d["content_hash"]) for d in docs)),
    }


def build(
    client: Lumen,
    kind: str,
    name: str,
    sets: Mapping[str, tuple[str, list[dict[str, Any]]]],
    seeds: Mapping[str, Any],
    split: Mapping[str, Any],
    options: Mapping[str, Any],
) -> dict[str, Any]:
    settings = client.get("/v1/settings")
    pipeline = settings.get("pipeline") or {}
    hashed = {s: dataset(cases) for s, (_, cases) in sets.items()}
    return {
        "run": name,
        "kind": kind,
        "created_at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "dataset": {s: q for s, (q, _) in hashed.items()},
        "gold": {s: g for s, (_, g) in hashed.items()},
        "sources": {c: sources(client, c) for c in sorted({c for c, _ in sets.values()})},
        "models": model_hashes(models_of(pipeline)),
        "config": {
            "server": settings.get("version"),
            "pipeline": pipeline,
            "calibration": settings.get("calibration"),
            "options": dict(options),
        },
        "commit": commit(),
        "hardware": {**hardware(), "server": server_profile(client)},
        "seeds": dict(seeds),
        "split": dict(split),
    }


def path(kind: str, name: str) -> Path:
    return RUNS / kind / name / "record.json"


def save(record: Mapping[str, Any]) -> Path:
    out = path(record["kind"], record["run"])
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(record, indent=2, sort_keys=True), encoding="utf-8")
    return out


def load(kind: str, name: str) -> dict[str, Any]:
    found = path(kind, name)
    if not found.exists():
        raise Mismatch(f"{kind} run {name} has no reproducibility record at {found}")
    record: dict[str, Any] = json.loads(found.read_text(encoding="utf-8"))
    return record


MODEL_KEYS = (("rerank", "model"), ("verify", "relevance_min"), ("verify", "relevance_model"))
MODEL_FIELDS = ("name", "embedder")


def without_models(record: Mapping[str, Any]) -> dict[str, Any]:
    config = dict(record.get("config") or {})
    pipeline = {k: dict(v) if isinstance(v, Mapping) else v for k, v in (config.get("pipeline") or {}).items()}
    for name in MODEL_FIELDS:
        pipeline.pop(name, None)
    for section, key in MODEL_KEYS:
        if isinstance(pipeline.get(section), dict):
            pipeline[section].pop(key, None)
    return {**record, "config": {**config, "pipeline": pipeline}}


def differences(a: Mapping[str, Any], b: Mapping[str, Any]) -> list[str]:
    return [f for f in FACTORS if a.get(f) != b.get(f)]


def guard(a: Mapping[str, Any], b: Mapping[str, Any], factor: str) -> None:
    if factor == "models":
        a, b = without_models(a), without_models(b)
    extra = [f for f in differences(a, b) if f != factor]
    if extra:
        raise Mismatch(f"runs differ in {', '.join(extra)} besides {factor}; not comparable")


def field(row: Mapping[str, Any], name: str) -> float | None:
    value: Any = row
    for part in name.split("."):
        value = value.get(part) if isinstance(value, Mapping) else None
    return float(value) if isinstance(value, int | float) else None


def paired_rows(
    baseline: Iterable[Mapping[str, Any]], candidate: Iterable[Mapping[str, Any]], metrics: Iterable[str]
) -> list[tuple[str, stats.Comparison]]:
    a = {r["case_id"]: r for r in baseline}
    b = {r["case_id"]: r for r in candidate}
    out = []
    for metric in metrics:
        shared = [i for i in a if i in b and field(a[i], metric) is not None and field(b[i], metric) is not None]
        before = [field(a[i], metric) or 0.0 for i in shared]
        after = [field(b[i], metric) or 0.0 for i in shared]
        out.append((metric, stats.paired(after, before)))
    return out
