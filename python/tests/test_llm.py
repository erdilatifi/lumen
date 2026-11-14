import os
from pathlib import Path

import pytest

from lumen_lab.llm import load_env


def test_load_env_accepts_quotes_and_trailing_semicolons(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    for key in ("LUMEN_T_A", "LUMEN_T_B", "LUMEN_T_C"):
        monkeypatch.delenv(key, raising=False)
    env = tmp_path / ".env"
    env.write_text("# keys\nLUMEN_T_A=\"abc\";\nLUMEN_T_B='xyz'\nLUMEN_T_C = plain \n", encoding="utf-8")
    load_env(env)
    assert (os.environ["LUMEN_T_A"], os.environ["LUMEN_T_B"], os.environ["LUMEN_T_C"]) == ("abc", "xyz", "plain")
