import numpy as np

from lumen_lab import projection


def lmn2(pks: list[int], clusters: list[int]) -> bytes:
    n = len(pks)
    parts = [
        b"LMN2",
        np.asarray([n], "<u4").tobytes(),
        np.asarray(pks, "<u4").tobytes(),
        np.zeros(3 * n, "<u2").tobytes(),
        np.zeros(n, "<u2").tobytes(),
        np.asarray(clusters, "<u2").tobytes(),
        np.zeros(n, "<u4").tobytes(),
        np.ones(n, "<u4").tobytes(),
    ]
    return b"".join(parts)


def test_parses_vector_export() -> None:
    blob = np.asarray([2, 3], "<u4").tobytes() + np.asarray([5, 9], "<u8").tobytes()
    blob += np.arange(6, dtype="<f4").tobytes()
    v = projection.parse_vectors(blob)
    assert v.pks.tolist() == [5, 9]
    assert v.values.shape == (2, 3)
    assert v.values[1].tolist() == [3.0, 4.0, 5.0]


def test_upload_keeps_clusters_and_moves_centroids() -> None:
    layout = projection.parse_layout(lmn2([5, 9, 11], [0, 1, 1]))
    positions = np.asarray([[0, 0, 0], [2, 0, 0], [4, 0, 0]], dtype=np.float32)
    clusters = [{"id": 0, "label": "a", "terms": [], "centroid": [9, 9, 9], "size": 1}, {"id": 1, "label": "b"}]
    body = projection.upload("umap", np.asarray([11, 5, 9], np.uint64), positions, layout, clusters)
    assert body["assignment"] == [1, 0, 1]
    assert body["clusters"][0]["centroid"] == [2.0, 0.0, 0.0]
    assert body["clusters"][1]["centroid"] == [2.0, 0.0, 0.0]
    assert body["clusters"][1]["size"] == 2
