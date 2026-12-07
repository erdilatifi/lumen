from __future__ import annotations

from importlib.metadata import entry_points

import pytest
from conftest import needs_binary

PASSAGE = "The cache is flushed when the server stops."


def test_plugin_is_registered_through_pytest11() -> None:
    found = {e.name: e.value for e in entry_points(group="pytest11")}
    assert found["lumen_verify"] == "lumen_verify.pytest_plugin"


@needs_binary
def test_fixture_passes_fails_and_names_the_sentence(
    pytester: pytest.Pytester, lexical: None
) -> None:
    pytester.makepyfile(
        f"""
        PASSAGE = {PASSAGE!r}

        def test_pass(assert_grounded):
            assert_grounded(PASSAGE, [PASSAGE])

        def test_fail(assert_grounded):
            assert_grounded("The moon is made of cheese.", [PASSAGE])
        """
    )
    result = pytester.runpytest("-p", "no:cacheprovider")
    result.assert_outcomes(passed=1, failed=1)
    result.stdout.fnmatch_lines(
        ["*sentence 1 [[]unsupported[]] score*The moon is made of cheese.*", "*reasons: *"]
    )
