from dataclasses import dataclass
from typing import Any

import numpy as np
from numpy.typing import NDArray


@dataclass(frozen=True)
class Vectors:
    pks: NDArray[np.uint64]
    values: NDArray[np.float32]


@dataclass(frozen=True)
class Layout:
    pks: NDArray[np.uint32]
    clusters: NDArray[np.uint16]


def parse_vectors(blob: bytes) -> Vectors:
    n, dim = np.frombuffer(blob, dtype="<u4", count=2)
    pks = np.frombuffer(blob, dtype="<u8", count=n, offset=8)
    values = np.frombuffer(blob, dtype="<f4", count=n * dim, offset=8 + 8 * n).reshape(n, dim)
    return Vectors(pks.astype(np.uint64), values.astype(np.float32))


def parse_layout(blob: bytes) -> Layout:
    if blob[:4] != b"LMN2":
        raise ValueError("not an LMN2 projection")
    n = int(np.frombuffer(blob, dtype="<u4", count=1, offset=4)[0])
    pks = np.frombuffer(blob, dtype="<u4", count=n, offset=8)
    clusters_at = 8 + 4 * n + 6 * n + 2 * n
    clusters = np.frombuffer(blob, dtype="<u2", count=n, offset=clusters_at)
    return Layout(pks.astype(np.uint32), clusters.astype(np.uint16))


def umap3(values: NDArray[np.float32], seed: int = 7, neighbours: int = 15) -> NDArray[np.float32]:
    import umap

    reducer = umap.UMAP(n_components=3, metric="cosine", n_neighbors=neighbours, min_dist=0.1, random_state=seed)
    return np.asarray(reducer.fit_transform(values), dtype=np.float32)


def upload(
    method: str,
    pks: NDArray[np.uint64],
    positions: NDArray[np.float32],
    layout: Layout,
    clusters: list[dict[str, Any]],
) -> dict[str, Any]:
    cluster_of = dict(zip(layout.pks.tolist(), layout.clusters.tolist(), strict=True))
    assignment = np.asarray([cluster_of.get(int(pk), 0) for pk in pks], dtype=np.uint16)
    moved = []
    for c in clusters:
        members = positions[assignment == c["id"]]
        centroid = members.mean(axis=0).tolist() if len(members) else [0.0, 0.0, 0.0]
        moved.append({**c, "centroid": centroid, "size": len(members)})
    return {
        "method": method,
        "chunk_pks": pks.tolist(),
        "positions": positions.tolist(),
        "assignment": assignment.tolist(),
        "clusters": moved,
    }
