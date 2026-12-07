from __future__ import annotations

import json
from typing import Any

import pytest
from conftest import ROOT
from google.protobuf import json_format
from opentelemetry.proto.collector.trace.v1.trace_service_pb2 import ExportTraceServiceRequest

OTLP = json.loads((ROOT / "schemas/examples/otel-0.1.json").read_text(encoding="utf-8"))
OPENINFERENCE_KINDS = {
    "LLM", "CHAIN", "TOOL", "RETRIEVER", "RERANKER", "EMBEDDING",
    "AGENT", "GUARDRAIL", "EVALUATOR", "PROMPT", "DECISION", "UNKNOWN",
}  # fmt: skip


def spans() -> list[dict[str, Any]]:
    return [s for r in OTLP["resourceSpans"] for c in r["scopeSpans"] for s in c["spans"]]


def attrs(span: dict[str, Any]) -> dict[str, Any]:
    return {a["key"]: next(iter(a["value"].values())) for a in span["attributes"]}


def test_example_parses_as_the_real_otlp_protobuf_request() -> None:
    request = json_format.ParseDict(OTLP, ExportTraceServiceRequest())
    body = request.SerializeToString()
    assert len(body) > 0
    again = ExportTraceServiceRequest()
    again.ParseFromString(body)
    assert len(again.resource_spans[0].scope_spans[0].spans) == len(spans())


def test_every_span_kind_is_an_openinference_kind() -> None:
    kinds = {attrs(s)["openinference.span.kind"] for s in spans()}
    assert kinds == {"GUARDRAIL", "RETRIEVER", "EVALUATOR"}
    assert kinds <= OPENINFERENCE_KINDS


def test_each_trace_has_one_root_for_langfuse() -> None:
    by_trace: dict[str, list[dict[str, Any]]] = {}
    for span in spans():
        by_trace.setdefault(span["traceId"], []).append(span)
    for members in by_trace.values():
        roots = [s for s in members if "parentSpanId" not in s]
        assert len(roots) == 1
        assert all(s["parentSpanId"] == roots[0]["spanId"] for s in members if s is not roots[0])


def test_root_carries_input_and_output_value() -> None:
    root = next(s for s in spans() if s["name"] == "lumen.verify")
    values = attrs(root)
    assert values["input.value"]
    assert "output.value" in values


def test_retriever_documents_follow_the_flattened_convention() -> None:
    retriever = next(s for s in spans() if s["name"] == "lumen.sources")
    values = attrs(retriever)
    assert values["retrieval.documents.0.document.id"]
    assert values["retrieval.documents.0.document.content"]
    metadata = values.get("retrieval.documents.0.document.metadata")
    if metadata is not None:
        assert isinstance(json.loads(metadata), dict)


def test_claims_are_evaluators_with_a_score_and_verdict() -> None:
    claims = [s for s in spans() if s["name"] == "lumen.claim"]
    assert claims
    for span in claims:
        values = attrs(span)
        assert values["input.value"]
        assert isinstance(values["lumen.claim.score"], float)
        assert values["lumen.claim.verdict"] in {
            "supported", "partial", "unsupported", "contradicted", "uncertain",
        }  # fmt: skip


def test_attribute_values_use_only_otlp_scalar_or_array_types() -> None:
    allowed = {"stringValue", "intValue", "doubleValue", "boolValue", "arrayValue"}
    for span in spans():
        for attribute in span["attributes"]:
            assert set(attribute["value"]) <= allowed, attribute["key"]


def test_timestamps_are_present_for_langfuse_ordering() -> None:
    for span in spans():
        assert int(span["startTimeUnixNano"]) <= int(span["endTimeUnixNano"])


@pytest.mark.parametrize("name", ["traceId", "spanId"])
def test_ids_are_lower_hex(name: str) -> None:
    for span in spans():
        int(span[name], 16)
        assert span[name] == span[name].lower()
