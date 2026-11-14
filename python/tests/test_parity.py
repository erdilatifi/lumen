import numpy as np

from lumen_lab import parity


def test_identical_and_scaled_vectors_pass() -> None:
    a = np.random.default_rng(1).normal(size=(50, 8)).astype(np.float32)
    assert parity.compare(a, a * 3).passed


def test_a_single_drifting_row_fails() -> None:
    a = np.random.default_rng(2).normal(size=(50, 8)).astype(np.float32)
    b = a.copy()
    b[7] = -b[7]
    result = parity.compare(a, b)
    assert not result.passed
    assert result.min < 0


def test_reads_the_lumen_matrix_format() -> None:
    blob = np.asarray([2, 2], "<u4").tobytes() + np.asarray([1, 2, 3, 4], "<f4").tobytes()
    assert parity.read_matrix(blob).tolist() == [[1.0, 2.0], [3.0, 4.0]]
