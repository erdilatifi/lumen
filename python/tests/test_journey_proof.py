import importlib
import sys
from pathlib import Path
from types import SimpleNamespace

import pytest

ADDRESS = "http://127.0.0.1:51342"


@pytest.fixture
def journey(monkeypatch: pytest.MonkeyPatch):
    monkeypatch.syspath_prepend(str(Path(__file__).parents[2] / "desktop"))
    yield importlib.import_module("journey_proof")
    for name in ("journey_proof", "proof", "update_server"):
        sys.modules.pop(name, None)


def test_the_log_of_the_run_before_does_not_count_as_serving(journey, monkeypatch: pytest.MonkeyPatch) -> None:
    before = [f"server listening {ADDRESS}", f"page {ADDRESS}/"]
    log = list(before)
    looked = 0

    def healthy(address: str) -> bool:
        nonlocal looked
        looked += 1
        if looked == 1:
            log.clear()
        return True

    def noted(start: str) -> list[str]:
        return [line[len(start) :] for line in log if line.startswith(start)]

    monkeypatch.setattr(journey, "healthy", healthy)
    computer = journey.Computer.__new__(journey.Computer)
    computer.app = SimpleNamespace(noted=noted)
    computer.desktop = SimpleNamespace(version=lambda: "0.0.1")
    held = []

    def watch(what: str, limit: float, check) -> None:
        held.append(check())
        log[:] = before
        held.append(check())

    monkeypatch.setattr(journey, "wait_until", watch)
    computer.serves("0.0.1")
    assert held == [False, True]
