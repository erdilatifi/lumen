# 0008. Qdrant through its REST API behind the `VectorIndex` trait

Status: accepted (M1)

## Context

The stack profile uses Qdrant; the lite profile uses the in-process flat index. The official Qdrant client is gRPC (tonic and prost), which adds build time and memory on a 6 GB laptop for a handful of calls.

## Decision

`QdrantIndex` uses reqwest against the REST API: create collection (HNSW `m`, `ef_construct`, optional int8 scalar quantisation), upsert, delete, `/points/query` and scroll. It implements the same `VectorIndex` trait as `FlatIndex` and runs the same conformance suite when `QDRANT_URL` is set.

## Consequences

- No gRPC toolchain. REST is slower per call than gRPC, which matters only under heavy load; the load test reports it.
- HNSW parameters are part of the index variant, so the leaderboard can compare them.
