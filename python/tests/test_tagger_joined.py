from pathlib import Path

import pytest

from lumen_lab.pii import score
from lumen_lab.pii import tagger_joined as joined
from lumen_lab.pii.score import Found

SMALL = {
    "primary": 0.97,
    "g_precision": 0.99,
    "tab_precision": 0.91,
    "trap_fp_per_1000": 0.0,
    "name": 0.80,
    "address": 0.97,
    "foreign": 0.60,
}
BETTER = SMALL | {"name": 0.90, "foreign": 0.80}


def test_joined_spans_cover_what_either_covers() -> None:
    one: list[Found] = [(0, 5, 0.9, "n")]
    other: list[Found] = [(3, 9, 0.9, "a"), (20, 22, 0.9, "n")]
    covered = score.mask([s[:2] for s in joined.join(one, other)])
    assert covered == score.mask([s[:2] for s in one]) | score.mask([s[:2] for s in other])


def test_a_gain_without_a_loss_passes() -> None:
    assert joined.decide(BETTER, SMALL, [])["passes"]


@pytest.mark.parametrize(
    "change",
    [
        {"name": 0.84},
        {"foreign": 0.64},
        {"address": 0.9699},
        {"primary": 0.9699},
        {"g_precision": 0.9899},
        {"tab_precision": 0.9099},
        {"trap_fp_per_1000": 10.1},
    ],
)
def test_each_condition_can_fail_alone(change: dict[str, float]) -> None:
    result = joined.decide(BETTER | change, SMALL, [])
    assert not result["passes"]
    assert sum(not ok for ok in result["checks"].values()) == 1


def test_a_failed_floor_fails() -> None:
    assert not joined.decide(BETTER, SMALL, ["email"])["passes"]


def test_another_file_is_refused(tmp_path: Path) -> None:
    (tmp_path / "spans.json").write_text("{}", encoding="utf-8")
    with pytest.raises(ValueError, match="stored file"):
        joined.check(tmp_path / "spans.json", "0" * 64)
