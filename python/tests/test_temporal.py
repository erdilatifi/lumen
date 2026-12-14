from pathlib import Path

import pytest

from lumen_lab import temporal

CHANGELOG = """# Changelog

## [1.1.0](https://example.com/1.1.0) - 2025-03-01

### Fixed

- keep [the cache](https://example.com/cache) warm ([#12](https://example.com/12))

## [1.0.1](https://example.com/1.0.1) - 2025-01-10

## [1.0.0](https://example.com/1.0.0) - 2025-01-10

### Added

- first release

## [0.9.0](https://example.com/0.9.0) - 2024-12-01

### Added

- preview
"""


def test_releases_drop_empty_entries_order_by_day_and_end_at_the_next_day() -> None:
    found = temporal.releases(CHANGELOG)
    assert [(r.version, r.day, r.until) for r in found] == [
        ("0.9.0", "2024-12-01", "2025-01-10"),
        ("1.0.0", "2025-01-10", "2025-03-01"),
        ("1.1.0", "2025-03-01", None),
    ]
    assert found[-1].body == "### Fixed\n\n- keep the cache warm"


def test_corpus_states_validity_and_the_release_it_supersedes(tmp_path: Path) -> None:
    found = temporal.releases(CHANGELOG)
    folder = temporal.write_corpus(found, tmp_path)
    text = (folder / "rmcp-1.0.0.md").read_text(encoding="utf-8")
    assert text.startswith(
        "---\nvalid_from: 2025-01-10\nvalid_until: 2025-03-01\nsupersedes: releases/rmcp-0.9.0.md\n---\n"
    )
    assert "## [1.0.0] - 2025-01-10" in text
    assert "valid_until" not in (folder / "rmcp-1.1.0.md").read_text(encoding="utf-8")


def test_dated_questions_fall_inside_each_window_and_name_the_release_valid_then() -> None:
    found = temporal.releases(CHANGELOG)
    dated = [q for q in temporal.questions(found) if q.family == "dated"]
    assert [(q.at, q.gold) for q in dated] == [("2024-12-21", "rmcp-0.9.0.md"), ("2025-02-04", "rmcp-1.0.0.md")]
    assert temporal.valid_at(found, "2024-11-30") is None


def test_judge_counts_every_hit_that_is_not_the_release_valid_then_as_stale() -> None:
    found = temporal.releases(CHANGELOG)
    q = temporal.Question("dated", "q", "2025-02-03", "rmcp-1.0.0.md")
    hits = [{"document_uri": f"C:\\c\\releases\\rmcp-{v}.md"} for v in ("1.1.0", "1.0.0", "0.9.0", "1.0.0", "1.0.0")]
    row = temporal.judge({"hits": hits}, q, found)
    assert row["recall@1"] is False and row["recall@5"] is True
    assert row["stale@1"] == 1.0 and row["stale@5"] == 0.4


def test_waiting_on_an_interrupted_job_ends_instead_of_polling_forever() -> None:
    class Unreachable:
        def get(self, path: str) -> dict[str, object]:
            raise AssertionError(f"polled {path} after the job was over")

    with pytest.raises(RuntimeError, match="interrupted"):
        temporal.wait(Unreachable(), {"id": "j", "status": "interrupted"}, poll=0)
