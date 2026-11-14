# 0007. MCP over plain JSON-RPC instead of the rmcp SDK

Status: accepted (M1)

## Context

Lumen exposes three read-only tools (`search_knowledge`, `ask_knowledge`, `get_source`) over MCP, on stdio for local agents and on `POST /mcp` for remote ones. The official Rust SDK (rmcp) is also Lumen's corpus B. It moves fast (v3.10 in November 2026), and it would pull its own transport stack and macros into a server that already has axum.

## Decision

Implement the subset of MCP that tool servers need by hand: `initialize` (protocol `2025-06-18`), `ping`, `tools/list`, `tools/call`, notifications, and JSON-RPC batches over HTTP. Tool results carry both `content` text and `structuredContent` with spans, confidence and a trace id. The handler is one function (`mcp::handle`) shared by both transports.

## Consequences

- About 200 lines, no new dependencies, and the tools share the engine and traces with the HTTP API.
- Resources, prompts, sampling and the streamable-HTTP session protocol are not implemented. Clients that require them need the SDK; switching later only replaces `mcp.rs`.
- Conformance is checked by integration tests (`tests/api.rs`), not by the SDK's test suite.
