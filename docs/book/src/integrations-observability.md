# Langfuse and Phoenix

`lumen evidence export` writes evidence records as OTLP/JSON traces (`lumen-otel/0.1`, schema `schemas/otel-0.1.json`) and sends nothing. One trace per record: a root `GUARDRAIL` span with the answer as `input.value` and the verified text as `output.value`, a `RETRIEVER` child with the passages as `retrieval.documents.N.document.*`, and one `EVALUATOR` child per sentence. The span kinds and attribute names are OpenInference's, which both tools read.

```bash
lumen evidence export records.jsonl --otlp trace.json
```

## What was tested, and what was not

Tested in CI with no network (`sdk/python/tests/test_otlp_contract.py`), on the committed example `schemas/examples/otel-0.1.json`:

- The file parses with the OpenTelemetry protobuf definitions (`ExportTraceServiceRequest`) and round-trips through its binary encoding, which is what Phoenix's collector reads.
- Every span kind is an OpenInference `openinference.span.kind` value.
- Each trace has exactly one root span, as Langfuse needs to build a trace, with start and end times.
- The root has `input.value` and `output.value`, which Langfuse maps to the observation input and output.
- Documents use the flattened `retrieval.documents.N.document.{id,content,metadata}` names, with `metadata` a JSON string.
- Attribute values use only OTLP scalar and array types.

Not tested: a live Langfuse or Phoenix. No backend runs in CI, so nothing here shows the traces render in either UI. What the vendors document, read on 2026-12-07: Langfuse takes OTLP over HTTP as JSON or protobuf (no gRPC) at `/api/public/otel/v1/traces` with Basic auth; it maps `input.value` and `output.value`, and a `langfuse.observation.type` it does not recognise falls back to a plain span. Its page does not say that `openinference.span.kind` sets the observation type, so expect `GUARDRAIL`, `RETRIEVER` and `EVALUATOR` to show as spans unless you add `langfuse.observation.type`. Phoenix documents OTLP over HTTP; its page does not state whether the HTTP endpoint accepts JSON, so send the protobuf encoding to Phoenix.

## Sending the file to Langfuse

```bash
curl -X POST "$LANGFUSE_HOST/api/public/otel/v1/traces" \
  -H "Authorization: Basic $(printf '%s:%s' "$LANGFUSE_PUBLIC_KEY" "$LANGFUSE_SECRET_KEY" | base64)" \
  -H "x-langfuse-ingestion-version: 4" \
  -H "Content-Type: application/json" \
  --data-binary @trace.json
```

This command has not been run against a Langfuse instance by this project.

## Sending the file to Phoenix

Phoenix is sent protobuf. Convert the file with `opentelemetry-proto`, then post it to your Phoenix collector's `/v1/traces` path with `Content-Type: application/x-protobuf`:

```python
import json
import sys

from google.protobuf import json_format
from opentelemetry.proto.collector.trace.v1.trace_service_pb2 import ExportTraceServiceRequest

request = json_format.ParseDict(json.load(open(sys.argv[1])), ExportTraceServiceRequest())
sys.stdout.buffer.write(request.SerializeToString())
```

The `/v1/traces` path is the OTLP/HTTP default, not something Phoenix's page confirmed; the conversion step is what the contract test runs.
