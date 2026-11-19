import json
import shutil
import time
from collections.abc import Sequence
from pathlib import Path
from typing import Any

from lumen_lab.client import Lumen


def write(path: Path, value: Any) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")


def pick_traces(summaries: list[dict[str, Any]], answers: int, retrievals: int) -> list[dict[str, Any]]:
    answered = [t for t in summaries if t["kind"] == "answer"]
    retrieved = [t for t in summaries if t["kind"] != "answer" and t.get("origin") != "eval"]
    return answered[:answers] + retrieved[:retrievals]


def export(client: Lumen, names: Sequence[str], out: Path, answers: int = 30, retrievals: int = 10) -> dict[str, int]:
    if out.exists():
        shutil.rmtree(out)
    collections = [c for c in client.get("/v1/collections") if c["name"] in names]
    manifest: dict[str, Any] = {
        "recorded_at": int(time.time() * 1000),
        "collections": collections,
        "indexes": {},
        "documents": {},
        "traces": [],
        "experiments": [],
        "eval_sets": [],
        "settings": client.get("/v1/settings"),
        "system": client.get("/v1/system"),
        "projections": {},
        "prompts": client.get("/v1/prompts"),
    }
    counts = {"documents": 0, "traces": 0, "projections": 0, "experiments": 0}
    ids = {c["id"] for c in collections}
    for c in collections:
        indexes = [i for i in client.indexes(c["id"]) if i["status"] == "ready"]
        manifest["indexes"][c["id"]] = indexes
        documents = client.get(f"/v1/collections/{c['id']}/documents")
        manifest["documents"][c["id"]] = documents
        for d in documents:
            write(out / "documents" / f"{d['id']}.json", client.get(f"/v1/documents/{d['id']}"))
        counts["documents"] += len(documents)
        write(out / "gaps" / f"{c['id']}.json", client.get(f"/v1/collections/{c['id']}/gaps"))
        for index in indexes:
            methods = client.get(f"/v1/indexes/{index['id']}/projection/meta")["methods"]
            manifest["projections"][index["id"]] = methods
            base = f"/v1/indexes/{index['id']}/projection"
            for method in methods:
                stem = out / "projections" / f"{index['id']}.{method}"
                write(Path(f"{stem}.json"), client.get(f"{base}/meta", method=method))
                Path(f"{stem}.bin").write_bytes(client.raw(base, method=method))
                counts["projections"] += 1
        traces = pick_traces(client.get("/v1/traces", collection=c["id"], limit=500), answers, retrievals)
        for t in traces:
            write(out / "traces" / f"{t['id']}.json", client.get(f"/v1/traces/{t['id']}"))
        manifest["traces"] += traces
        counts["traces"] += len(traces)
        for s in client.get("/v1/eval-sets", collection=c["id"]):
            manifest["eval_sets"].append(s)
            write(out / "eval" / f"{s['id']}.json", client.get(f"/v1/eval-sets/{s['id']}/cases"))
    for e in client.get("/v1/experiments"):
        if e.get("collection_id") not in ids:
            continue
        manifest["experiments"].append(e)
        write(out / "experiments" / f"{e['id']}.json", client.get(f"/v1/experiments/{e['id']}"))
        write(out / "experiments" / f"{e['id']}.frontier.json", client.get(f"/v1/experiments/{e['id']}/frontier"))
        counts["experiments"] += 1
    write(out / "manifest.json", manifest)
    return counts
