import json
import platform
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from typing import Any

import numpy as np

from lumen_lab.client import Lumen

BUDGET_MS = {
    "embed_ms": 30.0,
    "dense_ms": 10.0,
    "keyword_ms": 5.0,
    "fusion_pack_ms": 5.0,
    "rerank_ms": 700.0,
    "total_ms": 50.0,
}

QUESTIONS = [
    "What is ownership in Rust?",
    "How do I borrow a value mutably?",
    "What does the borrow checker prevent?",
    "When is a value dropped?",
    "How do lifetimes relate to references?",
    "What is the difference between String and &str?",
    "How do I define a struct with methods?",
    "What is an enum with data?",
    "How does match handle exhaustiveness?",
    "What does the ? operator do?",
    "How do I return a Result from main?",
    "What are trait objects?",
    "How do generics get monomorphized?",
    "What is the orphan rule for trait implementations?",
    "How does Box<T> allocate on the heap?",
    "What is Rc<T> used for?",
    "How does RefCell enforce borrowing at runtime?",
    "What is interior mutability?",
    "How do I spawn a thread?",
    "What are Send and Sync?",
    "How do channels pass messages between threads?",
    "How does Mutex<T> work with Arc?",
    "What is an iterator adaptor?",
    "How do closures capture their environment?",
    "What are Fn, FnMut and FnOnce?",
    "How do I write a declarative macro?",
    "What is unsafe Rust allowed to do?",
    "What is a raw pointer?",
    "How are modules and paths organized?",
    "What does pub(crate) mean?",
    "How does Cargo manage workspaces?",
    "What is pattern binding with @?",
    "What is the never type?",
    "How are integer overflows handled in debug builds?",
    "What is a const generic parameter?",
    "How does async/await desugar?",
    "What is the layout of a repr(C) struct?",
    "What are lifetime elision rules?",
    "What is a slice pattern?",
    "How does destructuring assignment work?",
]


PHRASINGS = (
    "{q}",
    "In Rust, {q}",
    "Briefly: {q}",
    "Explain {q}",
    "From the docs, {q}",
    "Question: {q}",
    "Tell me {q}",
)


def run(
    client: Lumen, collection: str, concurrency: int, rounds: int, rerank: bool, offset: int = 0
) -> list[dict[str, float]]:
    queries = [PHRASINGS[(offset + r) % len(PHRASINGS)].format(q=q) for r in range(rounds) for q in QUESTIONS]

    def one(q: str) -> dict[str, float]:
        start = time.perf_counter()
        r = client.retrieve(collection, q, rerank=rerank)
        timings: dict[str, float] = r["timings"]
        return {
            **timings,
            "wall_ms": (time.perf_counter() - start) * 1000,
            "fusion_pack_ms": timings["fusion_ms"] + timings["pack_ms"],
        }

    with ThreadPoolExecutor(max_workers=concurrency) as pool:
        return list(pool.map(one, queries))


def summarize(samples: list[dict[str, float]]) -> dict[str, dict[str, float]]:
    keys = ["embed_ms", "dense_ms", "keyword_ms", "fusion_pack_ms", "rerank_ms", "total_ms", "wall_ms"]
    return {
        k: {"p50": float(np.percentile(v, 50)), "p95": float(np.percentile(v, 95)), "p99": float(np.percentile(v, 99))}
        for k in keys
        if (v := [s[k] for s in samples])
    }


def measure(base_url: str, collection: str, out: Path, rounds: int = 3) -> dict[str, Any]:
    client = Lumen(base_url)
    index = client.indexes(collection)[0]
    client.retrieve(collection, "warm up the embedder and indexes")
    report: dict[str, Any] = {
        "collection": collection,
        "index": {k: index.get(k) for k in ("id", "pipeline", "embedder", "backend", "chunk_count")},
        "machine": {
            "platform": platform.platform(),
            "processor": platform.processor(),
            "python": platform.python_version(),
        },
        "budget_ms": BUDGET_MS,
        "note": (
            "Each query text is used once per server start, so query embeddings are not served from cache. "
            "total_ms budget applies to sequential retrieval without rerank; rerank budget is for the pipeline top_n."
        ),
        "runs": {},
    }
    if 2 * rounds + 1 > len(PHRASINGS):
        raise ValueError(f"at most {(len(PHRASINGS) - 1) // 2} rounds keep every query text unique")
    plan = [("sequential", 1, False, 0), ("concurrent_8", 8, False, rounds), ("rerank_sequential", 1, True, 2 * rounds)]
    for name, concurrency, rerank, offset in plan:
        samples = run(client, collection, concurrency, 1 if rerank else rounds, rerank, offset)
        report["runs"][name] = {
            "concurrency": concurrency,
            "rerank": rerank,
            "n": len(samples),
            "stages": summarize(samples),
        }
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(report, indent=2), encoding="utf-8")
    return report


def table(report: dict[str, Any]) -> str:
    lines = ["| Run | Stage | p50 ms | p95 ms | Budget p95 ms |", "| --- | --- | --- | --- | --- |"]
    for name, run_ in report["runs"].items():
        for stage, q in run_["stages"].items():
            budget = report["budget_ms"].get(stage)
            lines.append(
                f"| {name} | {stage} | {q['p50']:.1f} | {q['p95']:.1f} | {budget if budget is not None else ''} |"
            )
    return "\n".join(lines)
