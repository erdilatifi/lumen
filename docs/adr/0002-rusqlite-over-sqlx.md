# 0002. rusqlite instead of sqlx for the metadata store

Status: accepted (M0)

## Context

The plan names sqlx so that SQLite and Postgres share one driver. Postgres is a stretch goal that the plan drops first. sqlx's compile-time checked queries need a database at build time or an offline cache, and its macros add noticeable compile time and memory on a 6 GB machine.

## Decision

Use `rusqlite` with the bundled SQLite, a single writer connection and a small pool of reader connections (WAL allows concurrent readers). Queries are plain SQL in `crates/lumen-store/src/meta.rs`; the schema lives in `migrations/sqlite/`.

## Consequences

- Faster, lighter builds and no build-time database.
- A future Postgres backend means a second `Store` implementation behind a trait; the schema is portable SQL apart from `AUTOINCREMENT`.
- SQLite calls are synchronous. They are sub-millisecond for the query path; ingest runs on background tasks.
