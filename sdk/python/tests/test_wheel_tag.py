from pathlib import Path

import pytest
from hatchling.builders.wheel import WheelBuilder

ROOT = Path(__file__).resolve().parents[1]


def build(out: Path) -> str:
    return Path(next(WheelBuilder(str(ROOT)).build(directory=str(out), versions=["standard"]))).name


def test_wheel_is_pure_without_platform(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.delenv("LUMEN_WHEEL_PLATFORM", raising=False)
    assert build(tmp_path).endswith("-py3-none-any.whl")


def test_wheel_takes_platform_tag(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("LUMEN_WHEEL_PLATFORM", "win_amd64")
    assert build(tmp_path).endswith("-py3-none-win_amd64.whl")
