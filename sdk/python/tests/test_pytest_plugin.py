from __future__ import annotations

import sys
from importlib.metadata import entry_points

import pytest
from conftest import needs_binary

PASSAGE = "The cache is flushed when the server stops."


def test_plugin_is_registered_through_pytest11() -> None:
    if sys.version_info >= (3, 10):
        registered = entry_points(group="pytest11")
    else:
        registered = entry_points()["pytest11"]
    found = {e.name: e.value for e in registered}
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
