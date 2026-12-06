import copy
import json
from pathlib import Path
from typing import Any

import pytest
from jsonschema import Draft202012Validator

from lumen_lab.paths import ROOT

SCHEMAS = ROOT / "schemas"
EXAMPLES = SCHEMAS / "examples"
NAMES = ["evidence-0.1", "certificate-1", "span-gold-0.1", "otel-0.1"]


def load(path: Path) -> Any:
    return json.loads(path.read_text(encoding="utf-8"))


def validator(name: str) -> Draft202012Validator:
    return Draft202012Validator(load(SCHEMAS / f"{name}.json"))


def example(name: str) -> Any:
    return load(EXAMPLES / f"{name}.json")


def test_every_schema_is_listed() -> None:
    assert sorted(p.stem for p in SCHEMAS.glob("*.json")) == sorted(NAMES)


@pytest.mark.parametrize("name", NAMES)
def test_schema_is_valid_2020_12(name: str) -> None:
    schema = load(SCHEMAS / f"{name}.json")
    assert schema["$schema"] == "https://json-schema.org/draft/2020-12/schema"
    Draft202012Validator.check_schema(schema)


@pytest.mark.parametrize("name", NAMES)
def test_committed_example_is_valid(name: str) -> None:
    errors = list(validator(name).iter_errors(example(name)))
    assert errors == [], [e.message for e in errors]


def otel_root(trace: Any) -> Any:
    return trace["resourceSpans"][0]["scopeSpans"][0]["spans"][0]


def broken_otel_version(trace: Any) -> None:
    for attribute in otel_root(trace)["attributes"]:
        if attribute["key"] == "lumen.otel.version":
            attribute["value"]["stringValue"] = "0.2"


@pytest.mark.parametrize(
    ("name", "break_it"),
    [
        ("evidence-0.1", lambda r: r["claims"][0]["evidence"][0].pop("selector")),
        ("evidence-0.1", lambda r: r["claims"][0]["evidence"][0]["selector"].reverse()),
        ("certificate-1", lambda c: c.update(unexpected=True)),
        ("span-gold-0.1", lambda i: i.update(answerable=False)),
        ("otel-0.1", broken_otel_version),
        ("otel-0.1", lambda t: otel_root(t).update(parentSpanId="0" * 16)),
        ("otel-0.1", lambda t: otel_root(t)["attributes"][0].update(value={"intValue": 3})),
    ],
)
def test_a_broken_example_is_invalid(name: str, break_it: Any) -> None:
    item = copy.deepcopy(example(name))
    break_it(item)
    assert not validator(name).is_valid(item)
