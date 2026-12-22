from __future__ import annotations

import json
from collections.abc import Callable, Mapping, Sequence
from pathlib import Path
from typing import Any

from lumen_lab import backends

LOGIT_TOLERANCE = 1e-3
MIN_ORDERED = 0.875
FACTCG_AUTHORS = (
    "{premise}\n\nChoose your answer: based on the paragraph above can we conclude that "
    '"{claim}"?\n\nOPTIONS:\n- Yes\n- No\nI think the answer is '
)
TWINS: tuple[tuple[str, str, str], ...] = (
    (
        "The Harbour library opens at nine on weekdays and stays closed on Sundays.",
        "The Harbour library is closed on Sundays.",
        "The Harbour library is open on Sundays.",
    ),
    (
        "Release 4.1 raised the default timeout from 10 seconds to 30 seconds.",
        "The default timeout is now 30 seconds.",
        "The default timeout is now 5 seconds.",
    ),
    (
        "Mira planted six apple trees behind the barn last April.",
        "Apple trees were planted behind the barn.",
        "Pear trees were planted in front of the house.",
    ),
    (
        "The night ferry was cancelled on Friday because of strong wind.",
        "Strong wind caused the ferry cancellation.",
        "A crew strike caused the ferry cancellation.",
    ),
    (
        "The committee approved the budget by seven votes to two.",
        "The budget was approved.",
        "The budget was rejected.",
    ),
    (
        "Oskar teaches chemistry at a secondary school and coaches its rowing team.",
        "Oskar is a chemistry teacher.",
        "Oskar is a dentist.",
    ),
    (
        "The warehouse holds 400 pallets, of which 120 are currently empty.",
        "Some of the pallets are empty.",
        "All 400 pallets are full.",
    ),
    (
        "The museum moved its coin collection to the second floor in 2019.",
        "The coin collection is on the second floor since the 2019 move.",
        "The coin collection was sold in 2019.",
    ),
)


def pair(premise: str, claim: str) -> tuple[str, str | None]:
    return premise, claim


def single(template: str) -> Callable[[str, str], tuple[str, str | None]]:
    def frame(premise: str, claim: str) -> tuple[str, str | None]:
        return premise.join(part.replace("{claim}", claim) for part in template.split("{premise}")), None

    return frame


AUTHORS: Mapping[str, Callable[[str, str], tuple[str, str | None]]] = {
    "minicheck-roberta-large": pair,
    "minicheck-deberta-v3-large": pair,
    "factcg-deberta-v3-large": single(FACTCG_AUTHORS),
    "hhem-2.1-open": single(backends.HHEM_PROMPT),
}


def lumen_frame(record: Mapping[str, Any]) -> Callable[[str, str], tuple[str, str | None]]:
    return pair if record["input"] == "pair" else single(str(record["template"]))


Encode = Callable[[str, "str | None"], list[int]]
Logits = Callable[[list[int]], Sequence[float]]


def probability(logits: Sequence[float], index: int) -> float:
    import math

    top = max(logits)
    exp = [math.exp(x - top) for x in logits]
    return exp[index] / sum(exp)


def compare(
    name: str,
    record: Mapping[str, Any],
    lumen_encode: Encode,
    authors_encode: Encode,
    pytorch: Logits,
    exported: Logits,
) -> dict[str, Any]:
    rows: list[dict[str, Any]] = []
    for premise, supported, unsupported in TWINS:
        for label, claim in (("supported", supported), ("unsupported", unsupported)):
            ids = lumen_encode(*lumen_frame(record)(premise, claim))
            want = authors_encode(*AUTHORS[name](premise, claim))
            reference = list(pytorch(want))
            got = list(exported(ids))
            rows.append(
                {
                    "claim": claim,
                    "label": label,
                    "ids_equal": ids == want,
                    "pytorch_logits": reference,
                    "onnx_logits": got,
                    "logit_diff": max(abs(a - b) for a, b in zip(pytorch(ids), got, strict=True)),
                    "score": probability(got, record["supported_index"]),
                    "authors_score": probability(reference, record["supported_index"]),
                }
            )
    ordered = sum(rows[i]["score"] > rows[i + 1]["score"] for i in range(0, len(rows), 2)) / len(TWINS)
    failures = []
    if not all(r["ids_equal"] for r in rows):
        failures.append("token ids differ from the authors' framing")
    worst = max(r["logit_diff"] for r in rows)
    if worst > LOGIT_TOLERANCE:
        failures.append(f"ONNX logits differ from PyTorch by {worst:.4g}")
    if ordered < MIN_ORDERED:
        failures.append(f"the supported claim outscores its twin in only {ordered:.3f} of pairs")
    return {"name": name, "ordered": ordered, "max_logit_diff": worst, "failures": failures, "rows": rows}


def run(name: str, root: Path) -> dict[str, Any]:
    import onnxruntime
    import torch
    import transformers
    from tokenizers import Tokenizer

    candidate = backends.CANDIDATES[name]
    dest = root / name
    upstream = dest / "upstream"
    record = json.loads((dest / "backend.json").read_text(encoding="utf-8"))
    ours = Tokenizer.from_file(str(dest / "tokenizer.json"))
    ours.no_padding()
    tokenizer_dir = dest / "tokenizer" if candidate.tokenizer_repo else upstream
    theirs = transformers.AutoTokenizer.from_pretrained(tokenizer_dir, trust_remote_code=False)
    model = backends.load_model(candidate, upstream, dest)
    session = onnxruntime.InferenceSession(str(dest / "model.onnx"), providers=["CPUExecutionProvider"])
    first = record["output"] == "first_token"

    def lumen_encode(a: str, b: str | None) -> list[int]:
        return list((ours.encode(a) if b is None else ours.encode(a, b)).ids)

    def authors_encode(a: str, b: str | None) -> list[int]:
        return list(theirs(a, b)["input_ids"])

    def pytorch(ids: list[int]) -> list[float]:
        tensor = torch.tensor([ids])
        with torch.no_grad():
            out = model(tensor, attention_mask=torch.ones_like(tensor)).logits[0]
        return [float(x) for x in (out[0] if first else out)]

    def exported(ids: list[int]) -> list[float]:
        import numpy

        array = numpy.array([ids], dtype=numpy.int64)
        out = session.run(None, {"input_ids": array, "attention_mask": numpy.ones_like(array)})[0][0]
        return [float(x) for x in (out[0] if first else out)]

    report = compare(name, record, lumen_encode, authors_encode, pytorch, exported)
    as_pair = compare(name, {**record, "input": "pair"}, lumen_encode, authors_encode, pytorch, exported)
    return {
        **report,
        "id2label": getattr(model.config, "id2label", None),
        "supported_index": record["supported_index"],
        "as_pair": {"ordered": as_pair["ordered"], "scores": [r["score"] for r in as_pair["rows"]]},
        "versions": {"torch": torch.__version__, "transformers": transformers.__version__},
    }
