import hashlib
import json
from collections.abc import Iterable, Iterator
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from lumen_lab import reference
from lumen_lab.public_sets import fetch

QA = reference.QA_TASK
QUESTIONS = {"Summary": "Summarise the source text.", "Data2txt": "Describe the business using the data."}
TRAIN = "train"
B = "B"


class Stop(RuntimeError):
    pass


@dataclass(frozen=True)
class Allowed:
    responses: dict[str, str]
    units: dict[str, str]
    refused: dict[str, str]

    def check(self, ids: Iterable[str]) -> None:
        for response in ids:
            if response not in self.responses:
                reason = self.refused.get(response, "an unlisted response")
                raise Stop(f"the run stops: {reason}")

    def part(self, half: str = B) -> dict[str, str]:
        by_task: dict[str, set[str]] = {}
        for unit in self.units.values():
            by_task.setdefault(unit.split(":", 1)[0], set()).add(unit.split(":", 1)[1])
        chosen = set()
        for task, names in by_task.items():
            ordered = sorted(names, key=lambda n: hashlib.sha256(f"13:{n}".encode()).hexdigest())
            middle = (len(ordered) + 1) // 2
            kept = ordered[middle:] if half == B else ordered[:middle]
            chosen |= {f"{task}:{n}" for n in kept}
        return {r: s for r, s in self.responses.items() if self.units[s] in chosen}


def _rows(path: Path) -> Iterator[dict[str, Any]]:
    with path.open(encoding="utf-8") as lines:
        for line in lines:
            if line.strip():
                yield json.loads(line)


def _links(source: dict[str, Any]) -> dict[str, Any]:
    info = source["source_info"]
    return {
        "source_id": str(source["source_id"]),
        "question": str(info.get("question") or "").strip(),
        "passages": reference.split_passages(str(info.get("passages") or "")),
    }


def allow(responses: Path, source_info: Path, splits: dict[str, list[str]]) -> Allowed:
    tasks = {str(s["source_id"]): str(s["task_type"]) for s in _rows(source_info)}
    listed = {response: split for split, ids in splits.items() for response in ids}
    met = [(str(r["id"]), str(r["source_id"]), str(r["split"])) for r in _rows(responses)]
    refused: dict[str, str] = {}
    fit_sources = {source for response, source, _ in met if listed.get(response) == reference.FIT}
    linked = [_links(row) for row in _rows(source_info) if str(row["source_id"]) in fit_sources]
    group = {r["source_id"]: key for key, members in reference.groups(linked).items() for r in members}
    bad_groups: set[str] = set()
    for response, source, split in met:
        if source not in tasks:
            raise Stop("the run stops: a response has no source")
        if split != TRAIN:
            refused[response] = "a test response"
        elif tasks[source] == QA and listed.get(response) != reference.FIT:
            name = listed.get(response)
            refused[response] = f"a response of a reserved group ({name})" if name else "an unlisted QA response"
        if tasks[source] == QA and response in refused and source in group:
            bad_groups.add(group[source])
    allowed: dict[str, str] = {}
    units: dict[str, str] = {}
    for response, source, _ in met:
        if response in refused:
            continue
        task = tasks[source]
        if task == QA:
            if group.get(source) in bad_groups or source not in group:
                refused[response] = "a response of a group that is not wholly fit and train"
                continue
            units[source] = f"{task}:{group[source]}"
        else:
            units[source] = f"{task}:{source}"
        allowed[response] = source
    return Allowed(allowed, units, refused)


def texts(responses: Path, source_info: Path, allowed: Allowed, wanted: dict[str, str]) -> Iterator[dict[str, str]]:
    allowed.check(wanted)
    sources = {}
    for row in _rows(source_info):
        source = str(row["source_id"])
        if source not in set(wanted.values()):
            continue
        task, info = str(row["task_type"]), row["source_info"]
        if task == QA:
            question, body = str(info["question"]), str(info["passages"])
        else:
            question = QUESTIONS[task]
            body = info if isinstance(info, str) else json.dumps(info, ensure_ascii=False, indent=2)
        sources[source] = {"task": task, "question": question, "source": body}
    for row in _rows(responses):
        response = str(row["id"])
        if response in wanted:
            source = wanted[response]
            yield {"id": response, "source_id": source, "response": str(row["response"])} | sources[source]


def published(splits_from: str = reference.NAME) -> tuple[Path, Path, dict[str, list[str]]]:
    manifest = reference.load_manifest(name=splits_from)
    return fetch(reference.RESPONSES), fetch(reference.SOURCE_INFO), manifest["splits"]
