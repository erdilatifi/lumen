import json
import random
import urllib.request
from collections.abc import Mapping, Sequence
from pathlib import Path
from typing import Any

from lumen_lab.pii import generator
from lumen_lab.pii.score import Doc, Gold

TAB_REVISION = "558e09e26d6b36f5f78440074e6a233946d98bd9"
TAB_URL = "https://raw.githubusercontent.com/NorskRegnesentral/text-anonymization-benchmark/{revision}/{name}"
TAB_TRAIN_SAMPLE = 127
TAB_SAMPLE_SEED = 20261221
NEMO_REPOSITORY = "gretelai/synthetic_pii_finance_multilingual"
NEMO_REVISION = "7b844d16738527a04264f50214cb426a4cea0897"


def g_doc(document: generator.Document) -> Doc:
    entities = tuple(Gold(e.kind, ((e.start, e.end),), True, e.form, e.subtype) for e in document.entities)
    allowed = tuple((e.start, e.end) for e in document.entities)
    return Doc(document.id, "g", document.stratum, document.text, entities, allowed, document.traps)


def g_validation(count: int = generator.VALIDATION_DOCUMENTS) -> list[Doc]:
    return [g_doc(d) for d in generator.generate("validation", generator.VALIDATION_SEED, count)]


def tab_doc(raw: Mapping[str, Any]) -> Doc:
    entities: dict[str, list[tuple[int, int, str, str]]] = {}
    for annotator in raw["annotations"].values():
        for m in annotator["entity_mentions"]:
            entities.setdefault(m["entity_id"], []).append(
                (m["start_offset"], m["end_offset"], m["identifier_type"], m["entity_type"])
            )
    gold: list[Gold] = []
    allowed: list[tuple[int, int]] = []
    for mentions in entities.values():
        needed = tuple((start, end) for start, end, kind, _ in mentions if kind != "NO_MASK")
        if not needed:
            continue
        allowed.extend(needed)
        gold.append(Gold(mentions[0][3], needed, mentions[0][2] == "DIRECT"))
    return Doc(f"tab-{raw['doc_id']}", "tab", "en", raw["text"], tuple(gold), tuple(allowed))


def tab_file(split: str, cache: Path) -> Path:
    if split not in ("dev", "train"):
        raise ValueError("only the TAB dev and train splits may be read before the scored run")
    target = cache / f"echr_{split}.json"
    if not target.exists():
        cache.mkdir(parents=True, exist_ok=True)
        urllib.request.urlretrieve(TAB_URL.format(revision=TAB_REVISION, name=target.name), target)
    return target


def tab_docs(split: str, cache: Path) -> list[Doc]:
    raw = json.loads(tab_file(split, cache).read_text(encoding="utf-8"))
    return [tab_doc(d) for d in raw]


def sample(docs: Sequence[Doc], count: int) -> list[Doc]:
    ordered = sorted(docs, key=lambda d: d.id)
    return random.Random(TAB_SAMPLE_SEED).sample(ordered, min(count, len(ordered)))


def validation(cache: Path, documents: int, tab_documents: int | None = None) -> list[Doc]:
    tab = tab_docs("dev", cache) + sample(tab_docs("train", cache), TAB_TRAIN_SAMPLE)
    if tab_documents is not None:
        tab = tab[:tab_documents]
    return g_validation(documents) + tab


def nemo_doc(row: Mapping[str, Any], number: int) -> Doc:
    spans = json.loads(row["pii_spans"])
    entities = tuple(Gold(s["label"], ((s["start"], s["end"]),)) for s in spans)
    allowed = tuple((s["start"], s["end"]) for s in spans)
    stratum = "en" if row.get("language", "English") == "English" else "foreign"
    return Doc(f"n-{number:05d}", "n", stratum, row["generated_text"], entities, allowed)
