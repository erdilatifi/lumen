import importlib.util
from pathlib import Path
from types import ModuleType

import pytest

RUN = Path(__file__).resolve().parents[2] / "benchmarks" / "next-level" / "e2e" / "run.py"


@pytest.fixture(scope="module")
def run() -> ModuleType:
    spec = importlib.util.spec_from_file_location("e2e_run", RUN)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


@pytest.mark.parametrize("share", [0.4, 0.9, 1.0])
def test_a_machine_as_fast_as_the_reference_keeps_the_shipped_budget(run: ModuleType, share: float) -> None:
    assert run.load_budget_ms(run.REFERENCE_PACE_MS * share) == 20_000


def test_a_slower_machine_gets_as_much_more_time_as_it_is_slower(run: ModuleType) -> None:
    assert run.load_budget_ms(run.REFERENCE_PACE_MS * 1.5) == 30_000


def test_a_machine_too_slow_to_judge_is_an_error_and_not_a_pass(run: ModuleType) -> None:
    with pytest.raises(RuntimeError, match="too slow to judge"):
        run.load_budget_ms(run.REFERENCE_PACE_MS * (run.SLOWEST_PACE + 0.1))
