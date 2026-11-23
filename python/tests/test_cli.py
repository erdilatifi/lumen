from pathlib import Path
from typing import Any, cast

import pytest

from lumen_lab.cli import dropped_shares, find_eval_set, write_sheets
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


def test_sheets_refuse_to_overwrite_typed_labels_but_replace_blank_templates(tmp_path: Path) -> None:
    files = {"labels-r1.csv": "item,verdict,note\nA1,,\n", "sheet.md": "new"}
    write_sheets(tmp_path, files)
    write_sheets(tmp_path, files)
    (tmp_path / "labels-r1.csv").write_text("item,verdict,note\nA1,correct,\n", encoding="utf-8")
    with pytest.raises(SystemExit, match=r"labels-r1.csv already hold labels"):
        write_sheets(tmp_path, {**files, "sheet.md": "newer"})
    assert (tmp_path / "sheet.md").read_text(encoding="utf-8") == "new"


def test_dropped_shares_skip_unreported_intervals_and_name_the_metric() -> None:
    runs = {
        "nli": {
            "answer_auroc": {"value": 0.7, "dropped_share": 0.01},
            "at_risk": {"0.01": {"coverage": {"value": None, "dropped_share": 0.9}}},
            "by_model": [{"auroc": {"value": 0.4, "dropped_share": 0.2}}],
        }
    }
    assert max(dropped_shares(runs)) == (0.2, "/nli/by_model/0/auroc")
