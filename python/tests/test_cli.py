from typing import Any, cast

import pytest

from lumen_lab.cli import find_eval_set
from lumen_lab.client import Lumen


class Sets:
    def get(self, path: str, **params: Any) -> Any:
        return [{"id": "e1", "name": "first"}]


client = cast(Lumen, Sets())


def test_find_eval_set_by_name_or_id() -> None:
    assert find_eval_set(client, "docs", "first")["id"] == "e1"
    assert find_eval_set(client, "docs", "e1")["name"] == "first"


def test_missing_eval_set_says_what_exists_and_how_to_make_one() -> None:
    with pytest.raises(SystemExit) as exit:
        find_eval_set(client, "docs", "nosuch")
    message = str(exit.value)
    assert "it has: first" in message
    assert "lumen-lab testset --collection docs --name nosuch" in message
