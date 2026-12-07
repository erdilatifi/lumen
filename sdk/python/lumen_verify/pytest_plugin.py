from __future__ import annotations

from collections.abc import Callable

import pytest

from lumen_verify.grounding import Grounding
from lumen_verify.grounding import assert_grounded as _assert_grounded


@pytest.fixture(name="assert_grounded")
def assert_grounded_fixture() -> Callable[..., Grounding]:
    return _assert_grounded
