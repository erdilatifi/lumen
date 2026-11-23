import bisect
import re
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Any

import numpy as np

from lumen_lab.encoders import MODELS, session, tokenizer

BGE = MODELS / "bge-small-en-v1.5"
EPSILON = 0.05
TAU = 1.0
ITERATIONS = 200
TOLERANCE = 1e-6
FLAG_COSINE = 0.5
MAX_TOKENS = 512
CONTROL_SHARE = 0.005
POOLED_CONTROLS = ("exact", "trim", "format-number", "format-version")
WORD = re.compile(r"[^\W_]+|_", re.UNICODE)
STOPWORDS = frozenset(
    "the and for are but not you all any can had her was one our out has have this that with they from what when "
    "which will would there their been were than then them these those into also only such some each other more "
    "most very just about over your does how why who use used using its may must should could where here able "
    "being both same".split()
)
NEGATIONS = frozenset("not no never none nothing neither nor cannot without".split())


def content(word: str) -> bool:
    lower = word.lower()
    if any(c.isdigit() for c in word):
        return True
    return len(lower) > 2 and lower not in STOPWORDS and lower not in NEGATIONS


@dataclass(frozen=True)
class Piece:
    id: int
    word: str


@dataclass(frozen=True)
class Encoded:
    pieces: list[Piece]
    states: np.ndarray


@dataclass(frozen=True)
class Signal:
    residual: float
    flag: bool


Embed = Callable[[str], Encoded]


class Bge:
    def __init__(self, root: Path = BGE) -> None:
        self.session = session(root / "model.onnx")
        self.tokenizer = tokenizer(root / "tokenizer.json")
        self.tokenizer.no_padding()
        self.tokenizer.enable_truncation(MAX_TOKENS)
        self.cache: dict[str, Encoded] = {}

    def __call__(self, text: str) -> Encoded:
        if text not in self.cache:
            self.cache[text] = self.encode(text)
        return self.cache[text]

    def encode(self, text: str) -> Encoded:
        encoding = self.tokenizer.encode(text)
        ids = np.asarray([encoding.ids], dtype=np.int64)
        mask = np.ones_like(ids)
        feeds = {"input_ids": ids, "attention_mask": mask, "token_type_ids": np.zeros_like(ids)}
        hidden = self.session.run(None, {i.name: feeds[i.name] for i in self.session.get_inputs()})[0][0]
        keep = [i for i, special in enumerate(encoding.special_tokens_mask) if not special]
        spans = [(m.start(), m.end(), m.group()) for m in WORD.finditer(text)]
        words = [word_at(spans, text, encoding.offsets[i]) for i in keep]
        states = hidden[keep]
        states = states / np.maximum(np.linalg.norm(states, axis=1, keepdims=True), 1e-12)
        return Encoded([Piece(encoding.ids[i], w) for i, w in zip(keep, words, strict=True)], states)


def word_at(spans: Sequence[tuple[int, int, str]], text: str, offsets: tuple[int, int]) -> str:
    start, end = offsets
    i = bisect.bisect_right(spans, (start, float("inf"), "")) - 1
    if i >= 0 and spans[i][0] <= start < spans[i][1]:
        return spans[i][2]
    return text[start:end]


def logsumexp(x: np.ndarray, axis: int) -> np.ndarray:
    top = np.max(x, axis=axis, keepdims=True)
    top = np.where(np.isfinite(top), top, 0.0)
    return np.squeeze(top, axis=axis) + np.log(np.sum(np.exp(x - top), axis=axis))


def sinkhorn(cost: np.ndarray, a: np.ndarray, b: np.ndarray, epsilon: float = EPSILON, tau: float = TAU) -> np.ndarray:
    rho = tau / (tau + epsilon)
    log_a, log_b = np.log(a), np.log(b)
    f = np.zeros(len(a))
    g = np.zeros(len(b))
    for _ in range(ITERATIONS):
        f_next = -rho * epsilon * logsumexp((g[None, :] - cost) / epsilon + log_b[None, :], axis=1)
        g_next = -rho * epsilon * logsumexp((f_next[:, None] - cost) / epsilon + log_a[:, None], axis=0)
        change = max(np.max(np.abs(f_next - f)), np.max(np.abs(g_next - g)))
        f, g = f_next, g_next
        if change < TOLERANCE:
            break
    plan: np.ndarray = np.exp((f[:, None] + g[None, :] - cost) / epsilon + log_a[:, None] + log_b[None, :])
    return plan


def massed(encoded: Encoded) -> tuple[list[int], np.ndarray]:
    keep = [i for i, p in enumerate(encoded.pieces) if content(p.word)]
    return keep, np.full(len(keep), 1.0 / len(keep)) if keep else np.zeros(0)


def digit(word: str) -> bool:
    return any(c.isdigit() for c in word)


def capitalised(word: str) -> bool:
    return word[:1].isupper()


def signal(claim: Encoded, premise: Encoded) -> Signal:
    rows, w = massed(claim)
    cols, v = massed(premise)
    if not rows:
        return Signal(0.0, False)
    if not cols:
        return Signal(1.0, False)
    cosine = claim.states[rows] @ premise.states[cols].T
    plan = sinkhorn(1.0 - cosine, w, v)
    sent = plan.sum(axis=1)
    residual = float(np.sum(w * np.maximum(0.0, 1.0 - sent / w)))
    claim_ids = {p.id for p in claim.pieces}
    premise_ids = {p.id for p in premise.pieces}
    flag = False
    for j, row in enumerate(rows):
        piece = claim.pieces[row]
        if piece.id in premise_ids:
            continue
        k = int(np.argmax(plan[j]))
        rival = premise.pieces[cols[k]]
        if rival.id in claim_ids or cosine[j, k] < FLAG_COSINE:
            continue
        if (digit(piece.word) and digit(rival.word)) or (capitalised(piece.word) and capitalised(rival.word)):
            flag = True
            break
    return Signal(residual, flag)


def score(
    items: Sequence[Mapping[str, Any]], rows: Sequence[Mapping[str, Any]], verifier: str, embed: Embed
) -> list[dict[str, Any]]:
    claims = {i["id"]: i["claim"] for i in items}
    out = []
    for row in rows:
        if row["verifier"] != verifier or row["id"] not in claims or not row.get("evidence"):
            continue
        s = signal(embed(claims[row["id"]]), embed(row["evidence"]))
        out.append({"id": row["id"], "residual": round(s.residual, 6), "flag": s.flag})
    return out


def shares(values: Mapping[str, np.ndarray], threshold: float) -> dict[str, float]:
    return {k: float(np.mean(v > threshold)) if len(v) else float("nan") for k, v in values.items()}


def threshold(
    values: Mapping[str, np.ndarray], constructions: Sequence[str] = POOLED_CONTROLS, share: float = CONTROL_SHARE
) -> float:
    pooled = [np.sort(values[c]) for c in constructions if len(values.get(c, ()))]
    candidates = np.unique(np.concatenate([[0.0], *pooled]))
    above = np.mean([1.0 - np.searchsorted(v, candidates, side="right") / len(v) for v in pooled], axis=0)
    return float(candidates[np.argmax(above <= share)])


def by_construction(items: Sequence[Mapping[str, Any]], residuals: Mapping[str, float]) -> dict[str, np.ndarray]:
    groups: dict[str, list[float]] = {}
    for i in items:
        if i["id"] in residuals:
            groups.setdefault(i["construction"], []).append(residuals[i["id"]])
    return {k: np.asarray(v) for k, v in groups.items()}


def threshold_interval(
    items: Sequence[Mapping[str, Any]], residuals: Mapping[str, float], resamples: int = 2_000, seed: int = 7
) -> tuple[float, float]:
    documents: dict[str, list[Mapping[str, Any]]] = {}
    for i in items:
        documents.setdefault(i["premise"]["document_id"], []).append(i)
    groups = list(documents.values())
    rng = np.random.default_rng(seed)
    draws = []
    for picks in rng.integers(0, len(groups), size=(resamples, len(groups))):
        sample = [i for p in picks for i in groups[p]]
        draws.append(threshold(by_construction(sample, residuals)))
    low, high = np.percentile(draws, [2.5, 97.5])
    return float(low), float(high)
