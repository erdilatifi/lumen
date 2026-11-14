# 0009. Prometheus text metrics, no OpenTelemetry exporter

Status: accepted (M1)

## Context

The plan asks for per-stage latency, queue depth and error rates under load. OpenTelemetry adds several crates and a collector to run. Every request already produces a trace row with per-stage timings in SQLite.

## Decision

`GET /metrics` serves Prometheus text format from in-process counters and fixed-bucket histograms: requests and latency by route, retrieval stage latency, answer and first-token latency, answers by outcome, rate-limited requests, generation cache hits, an open-breaker gauge per provider, embedding batches and queue depth, in-flight requests and uptime. Detailed per-request timing lives in traces, which the UI reads directly.

## Consequences

- The compose stack scrapes `/metrics` with Prometheus and shows it in Grafana; no collector.
- Distributed tracing across services is out of scope; Lumen is one process.
