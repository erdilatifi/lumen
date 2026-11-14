import json
import subprocess
import tempfile
from dataclasses import dataclass
from pathlib import Path

import numpy as np
from numpy.typing import NDArray

FLOAT_FLOOR = 0.999


@dataclass(frozen=True)
class Parity:
    n: int
    min: float
    mean: float
    p01: float

    @property
    def passed(self) -> bool:
        return self.min >= FLOAT_FLOOR

    def __str__(self) -> str:
        verdict = "pass" if self.passed else "below"
        return f"{self.n} texts: cosine min {self.min:.5f}, 1st pct {self.p01:.5f}, mean {self.mean:.5f} ({verdict})"


def read_matrix(blob: bytes) -> NDArray[np.float32]:
    n, dim = np.frombuffer(blob, dtype="<u4", count=2)
    return np.frombuffer(blob, dtype="<f4", count=n * dim, offset=8).reshape(n, dim)


def compare(a: NDArray[np.float32], b: NDArray[np.float32]) -> Parity:
    if a.shape != b.shape:
        raise ValueError(f"shape mismatch {a.shape} vs {b.shape}")
    na = a / np.linalg.norm(a, axis=1, keepdims=True)
    nb = b / np.linalg.norm(b, axis=1, keepdims=True)
    cos = (na * nb).sum(axis=1)
    return Parity(len(cos), float(cos.min()), float(cos.mean()), float(np.percentile(cos, 1)))


def embed(lumen: str, model: str, texts: list[str], query: bool) -> NDArray[np.float32]:
    with tempfile.TemporaryDirectory() as tmp:
        source, target = Path(tmp) / "texts.jsonl", Path(tmp) / "vectors.f32"
        source.write_text("".join(json.dumps(t) + "\n" for t in texts), encoding="utf-8")
        command = [lumen, "lab", "embed", str(source), "--model", model, "--out", str(target)]
        subprocess.run([*command, *(["--query"] if query else [])], check=True)
        return read_matrix(target.read_bytes()).copy()


def check(lumen: str, model: str, reference: Path, query: bool) -> Parity:
    with np.load(reference, allow_pickle=False) as data:
        texts = [str(t) for t in data["texts"]]
        expected = np.asarray(data["vectors"], dtype=np.float32)
    return compare(embed(lumen, model, texts, query), expected)
