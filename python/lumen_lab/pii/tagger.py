from __future__ import annotations

import json
import re
import time
from collections.abc import Callable, Iterator, Sequence
from pathlib import Path
from typing import Any

import numpy as np
from numpy.typing import NDArray

from lumen_lab.pii.worker import Found, fingerprint, peak_mb, windows

MAX_TOKENS = 512
THRESHOLD = 0.80
OUTSIDE = "O"
FILES = ("model.onnx", "tokenizer.json", "config.json")
Offsets = Sequence[tuple[int, int]]


def label_map(config: dict[str, Any]) -> list[str]:
    raw = {int(k): str(v) for k, v in config["id2label"].items()}
    if sorted(raw) != list(range(len(raw))):
        raise ValueError("id2label does not number the labels from 0 without gaps")
    labels = [raw[i] for i in range(len(raw))]
    if labels.count(OUTSIDE) != 1:
        raise ValueError(f"id2label needs the label {OUTSIDE} exactly once")
    odd = [v for v in labels if v != OUTSIDE and not re.fullmatch(r"[BI]-.+", v)]
    if odd:
        raise ValueError(f"id2label holds {odd[0]!r}, which is neither {OUTSIDE} nor a B- or I- label")
    if len(set(labels)) != len(labels):
        raise ValueError("id2label repeats a label")
    return labels


def pieces(text: str, fits: Callable[[str], bool], offset: int = 0) -> Iterator[tuple[int, str]]:
    if not text or fits(text):
        yield offset, text
        return
    words = [m.span() for m in re.finditer(r"\S+", text)]
    if len(words) > 1:
        middle = len(words) // 2
        left, right = words[middle - 1][1], words[middle][0]
    elif len(text) > 1:
        left = right = len(text) // 2
    else:
        raise ValueError("one character is longer than the token limit")
    yield from pieces(text[:left], fits, offset)
    yield from pieces(text[right:], fits, offset + right)


def grouped(
    probabilities: NDArray[np.float64], offsets: Offsets, special: Sequence[int], labels: list[str]
) -> list[Found]:
    out: list[Found] = []
    run: list[tuple[int, int, float]] = []
    entity = OUTSIDE

    def close() -> None:
        if run and entity != OUTSIDE:
            out.append((run[0][0], run[-1][1], sum(s for _, _, s in run) / len(run), entity))
        run.clear()

    for row, (start, end), skip in zip(probabilities, offsets, special, strict=True):
        if skip:
            continue
        best = int(row.argmax())
        label = labels[best]
        name = label if label == OUTSIDE else label[2:]
        if name != entity or label.startswith("B-"):
            close()
            entity = name
        run.append((start, end, float(row[best])))
    close()
    return out


def softmax(logits: NDArray[Any]) -> NDArray[np.float64]:
    values = np.asarray(logits, dtype=np.float64)
    shifted = np.exp(values - values.max(axis=-1, keepdims=True))
    return np.asarray(shifted / shifted.sum(axis=-1, keepdims=True), dtype=np.float64)


class Tagger:
    def __init__(self, folder: Path, model: Path | None = None, threads: int | None = None) -> None:
        import onnxruntime
        import tokenizers

        self.labels = label_map(json.loads((folder / "config.json").read_text(encoding="utf-8")))
        self.tokenizer = tokenizers.Tokenizer.from_file(str(folder / "tokenizer.json"))
        self.tokenizer.no_padding()
        self.tokenizer.no_truncation()
        options = onnxruntime.SessionOptions()
        if threads is not None:
            options.intra_op_num_threads = threads
        self.session = onnxruntime.InferenceSession(
            str(model or folder / "model.onnx"), options, providers=["CPUExecutionProvider"]
        )
        width = self.session.get_outputs()[0].shape[-1]
        if width != len(self.labels):
            raise ValueError(f"the model scores {width} labels and config.json names {len(self.labels)}")

    def fits(self, text: str) -> bool:
        return len(self.tokenizer.encode(text).ids) <= MAX_TOKENS

    def one(self, text: str) -> list[Found]:
        encoded = self.tokenizer.encode(text)
        inputs = {
            "input_ids": np.array([encoded.ids], dtype=np.int64),
            "attention_mask": np.array([encoded.attention_mask], dtype=np.int64),
        }
        logits = self.session.run(None, inputs)[0][0]
        return grouped(softmax(logits), encoded.offsets, encoded.special_tokens_mask, self.labels)

    def __call__(self, text: str) -> list[Found]:
        best: dict[tuple[int, int, str], float] = {}
        for offset, window in windows(text):
            for start, piece in pieces(window, self.fits, offset):
                for a, b, score, label in self.one(piece):
                    key = (a + start, b + start, label)
                    best[key] = max(score, best.get(key, 0.0))
        return sorted((a, b, score, label) for (a, b, label), score in best.items())


def differences(one: Sequence[Found], other: Sequence[Found], threshold: float) -> list[tuple[int, int, str]]:
    a, b = ({(s[0], s[1], s[3]) for s in found if s[2] >= threshold} for found in (one, other))
    return sorted(a ^ b)


def score_gap(one: Sequence[Found], other: Sequence[Found]) -> float:
    a, b = ({(s[0], s[1], s[3]): s[2] for s in found} for found in (one, other))
    return max((abs(a[k] - b[k]) for k in a.keys() & b.keys()), default=0.0)


def agreement(one: Sequence[Sequence[Found]], other: Sequence[Sequence[Found]], threshold: float) -> dict[str, Any]:
    pairs = list(zip(one, other, strict=True))
    return {
        "sentences": len(pairs),
        "threshold": threshold,
        "spans": sum(s[2] >= threshold for found in one for s in found),
        "differences": [[i, *d] for i, (a, b) in enumerate(pairs) for d in differences(a, b, threshold)],
        "max_score_gap": max((score_gap(a, b) for a, b in pairs), default=0.0),
    }


def tag(name: str, folder: Path, rows: Sequence[dict[str, str]], threads: int | None = None) -> dict[str, Any]:
    size = (folder / "model.onnx").stat().st_size / 1e6
    tagger = Tagger(folder, threads=threads)
    tagger("Warm up with Jane Doe at jane@example.com.")
    docs = {}
    for row in rows:
        started = time.perf_counter()
        spans = tagger(row["text"])
        ms = (time.perf_counter() - started) * 1000
        docs[row["id"]] = {"ms": ms, "spans": spans, "text": fingerprint(row["text"])}
    return {"system": name, "meta": {"model_mb": size, "peak_mb": peak_mb()}, "docs": docs}
