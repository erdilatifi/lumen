import json
import string
from collections.abc import Callable, Iterator, Sequence
from pathlib import Path
from typing import Any, Protocol

import numpy as np

from lumen_lab.client import Lumen

MODELS = Path.home() / ".cache" / "lumen" / "models"
SPARSE = "opensearch-sparse-doc-v3-distill"
COLBERT = "answerai-colbert-small-v1"
PAGE = 500
SPARSE_BATCH = 4
COLBERT_BATCH = 16
SPARSE_MAX_TOKENS = 512
QUERY_TOKENS = 32
DOC_TOKENS = 300


class Encoder(Protocol):
    name: str

    def queries(self, texts: Sequence[str]) -> Any: ...

    def scores(self, queries: Any, texts: Sequence[str]) -> np.ndarray: ...


def session(path: Path) -> Any:
    import onnxruntime as ort

    return ort.InferenceSession(str(path), providers=["CPUExecutionProvider"])


def tokenizer(path: Path) -> Any:
    from tokenizers import Tokenizer

    return Tokenizer.from_file(str(path))


def feed(sess: Any, ids: np.ndarray, mask: np.ndarray) -> dict[str, np.ndarray]:
    inputs = {"input_ids": ids, "attention_mask": mask, "token_type_ids": np.zeros_like(ids)}
    return {i.name: inputs[i.name] for i in sess.get_inputs()}


def padded(rows: Sequence[Sequence[int]], pad: int) -> tuple[np.ndarray, np.ndarray]:
    width = max(len(r) for r in rows)
    ids = np.full((len(rows), width), pad, dtype=np.int64)
    mask = np.zeros((len(rows), width), dtype=np.int64)
    for i, r in enumerate(rows):
        ids[i, : len(r)] = r
        mask[i, : len(r)] = 1
    return ids, mask


class Sparse:
    name = "sparse"

    def __init__(self, root: Path = MODELS / SPARSE) -> None:
        self.session = session(root / "sparse.onnx")
        self.tokenizer = tokenizer(root / "tokenizer.json")
        self.tokenizer.no_padding()
        self.tokenizer.enable_truncation(SPARSE_MAX_TOKENS)
        self.pad = self.tokenizer.token_to_id("[PAD]")
        weights = json.loads((root / "idf.json").read_text(encoding="utf-8"))
        self.idf = np.zeros(self.tokenizer.get_vocab_size(), dtype=np.float32)
        for token, weight in weights.items():
            found = self.tokenizer.token_to_id(token)
            if found is not None:
                self.idf[found] = weight

    def queries(self, texts: Sequence[str]) -> np.ndarray:
        out = np.zeros((len(texts), self.idf.size), dtype=np.float32)
        for row, text in zip(out, texts, strict=True):
            ids = sorted(set(self.tokenizer.encode(text).ids))
            row[ids] = self.idf[ids]
        return out

    def documents(self, texts: Sequence[str]) -> np.ndarray:
        ids, mask = padded([e.ids for e in self.tokenizer.encode_batch(list(texts))], self.pad)
        vectors: np.ndarray = self.session.run(None, feed(self.session, ids, mask))[0]
        return vectors

    def scores(self, queries: np.ndarray, texts: Sequence[str]) -> np.ndarray:
        return np.concatenate(
            [queries @ self.documents(texts[i : i + SPARSE_BATCH]).T for i in range(0, len(texts), SPARSE_BATCH)],
            axis=1,
        )


class Colbert:
    name = "colbert"

    def __init__(self, root: Path = MODELS / COLBERT) -> None:
        self.session = session(root / "model.onnx")
        self.tokenizer = tokenizer(root / "tokenizer.json")
        self.tokenizer.no_padding()
        self.tokenizer.no_truncation()
        self.cls, self.sep = self.tokenizer.token_to_id("[CLS]"), self.tokenizer.token_to_id("[SEP]")
        self.query_marker = self.tokenizer.token_to_id("[unused0]")
        self.doc_marker = self.tokenizer.token_to_id("[unused1]")
        self.mask_token, self.pad = self.tokenizer.token_to_id("[MASK]"), self.tokenizer.token_to_id("[PAD]")
        self.punctuation = {self.tokenizer.token_to_id(c) for c in string.punctuation} - {None}

    def body(self, text: str, limit: int) -> list[int]:
        return list(self.tokenizer.encode(text, add_special_tokens=False).ids)[: limit - 3]

    def embed(self, ids: np.ndarray, mask: np.ndarray) -> np.ndarray:
        out: np.ndarray = self.session.run(None, feed(self.session, ids, mask))[0]
        normed: np.ndarray = out / np.maximum(np.linalg.norm(out, axis=-1, keepdims=True), 1e-12)
        return normed

    def queries(self, texts: Sequence[str]) -> np.ndarray:
        rows = [[self.cls, self.query_marker, *self.body(t, QUERY_TOKENS), self.sep] for t in texts]
        ids, mask = padded(rows, self.pad)
        full = np.full((len(rows), QUERY_TOKENS), self.mask_token, dtype=np.int64)
        full[:, : ids.shape[1]] = np.where(mask == 1, ids, self.mask_token)
        attend = np.zeros_like(full)
        attend[:, : mask.shape[1]] = mask
        return self.embed(full, attend)

    def documents(self, texts: Sequence[str]) -> tuple[np.ndarray, np.ndarray]:
        rows = [[self.cls, self.doc_marker, *self.body(t, DOC_TOKENS), self.sep] for t in texts]
        ids, mask = padded(rows, self.pad)
        keep = mask * ~np.isin(ids, list(self.punctuation))
        return self.embed(ids, mask), keep.astype(bool)

    def scores(self, queries: np.ndarray, texts: Sequence[str]) -> np.ndarray:
        parts = []
        for i in range(0, len(texts), COLBERT_BATCH):
            docs, keep = self.documents(texts[i : i + COLBERT_BATCH])
            sim = np.einsum("qtd,bld->qbtl", queries, docs)
            sim = np.where(keep[None, :, None, :], sim, -np.inf)
            parts.append(sim.max(axis=3).sum(axis=2))
        return np.concatenate(parts, axis=1)


BUILDERS: dict[str, Callable[[], Encoder]] = {"sparse": Sparse, "colbert": Colbert}


def chunks(client: Lumen, index_id: str) -> Iterator[list[dict[str, Any]]]:
    after: str | None = "0"
    while after is not None:
        page = client.get(f"/v1/indexes/{index_id}/chunks", after=after, limit=PAGE)
        if page["items"]:
            yield page["items"]
        after = page["next"]


def top_hits(
    client: Lumen,
    index_id: str,
    encoder: Encoder,
    questions: Sequence[str],
    k: int,
    progress: Callable[[int], None] = lambda done: None,
) -> list[list[dict[str, Any]]]:
    queries = encoder.queries(questions)
    best = np.full((len(questions), 0), -np.inf, dtype=np.float32)
    kept: list[dict[str, Any]] = []
    done = 0
    for page in chunks(client, index_id):
        spans = [{"document_id": c["document_id"], "start": c["start"], "end": c["end"]} for c in page]
        scored = np.concatenate([best, encoder.scores(queries, [c["text"] for c in page])], axis=1)
        pool = kept + spans
        order = np.argsort(-scored, axis=1, kind="stable")[:, :k]
        chosen = sorted(set(order.ravel().tolist()))
        remap = {old: new for new, old in enumerate(chosen)}
        kept = [pool[i] for i in chosen]
        width = len(chosen)
        best = np.full((len(questions), width), -np.inf, dtype=np.float32)
        for q in range(len(questions)):
            for i in order[q]:
                best[q, remap[int(i)]] = scored[q, i]
        done += len(page)
        progress(done)
    ranked = np.argsort(-best, axis=1, kind="stable")[:, :k]
    return [[kept[int(i)] for i in row if np.isfinite(best[q, i])] for q, row in enumerate(ranked)]
