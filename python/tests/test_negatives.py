import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "benchmarks" / "train"))

import negatives

DOC = ["Cargo builds Rust packages.", "The lock file pins every version.", "Tests live beside the code."]


def test_an_edge_is_deleted_when_nothing_else_states_it() -> None:
    assert negatives.delete_edge(DOC, {1}) == [DOC[0], DOC[2]]


def test_an_edge_stated_twice_is_refused() -> None:
    assert negatives.delete_edge([*DOC, "Every version is pinned in the lock file."], {1}) is None


def test_a_swapped_number_is_not_in_the_document() -> None:
    assert negatives.swap_value("It has 2 stages.", ["It has 2 stages.", "Step 3 is last."]) == "It has 4 stages."
