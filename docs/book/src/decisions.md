# Design decisions

Each significant choice is recorded as an architecture decision record in `docs/adr/`, with the context, the options considered and the consequences. Measurements behind them are in `docs/devlog/`, one file per milestone, and the numbers in `benchmarks/results/`.

| ADR | Decision |
| --- | --- |
| 0001 | [Lite profile first: SQLite, exact vector search, embedded tantivy](https://github.com/erdilatifi/lumen/blob/main/docs/adr/0001-lite-profile-first.md) |
| 0002 | [rusqlite instead of sqlx for the metadata store](https://github.com/erdilatifi/lumen/blob/main/docs/adr/0002-rusqlite-over-sqlx.md) |
| 0003 | [Spans are Unicode code-point offsets; tokens are word and punctuation units](https://github.com/erdilatifi/lumen/blob/main/docs/adr/0003-spans-tokens-and-offsets.md) |
| 0004 | [CPU models through ONNX Runtime, pinned by revision](https://github.com/erdilatifi/lumen/blob/main/docs/adr/0004-models-and-pins.md) |
| 0005 | [Corpora and pins](https://github.com/erdilatifi/lumen/blob/main/docs/adr/0005-corpora.md) |
| 0006 | [One OpenAI-compatible client, `local_only` by default, extractive fallback](https://github.com/erdilatifi/lumen/blob/main/docs/adr/0006-llm-providers-and-policy.md) |
| 0007 | [MCP over plain JSON-RPC instead of the rmcp SDK](https://github.com/erdilatifi/lumen/blob/main/docs/adr/0007-hand-rolled-mcp.md) |
| 0008 | [Qdrant through its REST API behind the `VectorIndex` trait](https://github.com/erdilatifi/lumen/blob/main/docs/adr/0008-qdrant-over-rest.md) |
| 0009 | [Prometheus text metrics, no OpenTelemetry exporter](https://github.com/erdilatifi/lumen/blob/main/docs/adr/0009-prometheus-metrics.md) |
| 0010 | [Citation tags belong to the sentence before them](https://github.com/erdilatifi/lumen/blob/main/docs/adr/0010-citation-sentence-attachment.md) |
| 0011 | [The quality gate compares against a committed baseline](https://github.com/erdilatifi/lumen/blob/main/docs/adr/0011-quality-gate-against-a-committed-baseline.md) |
| 0012 | [The live verifier is nli-deberta-v3-xsmall, checked per clause](https://github.com/erdilatifi/lumen/blob/main/docs/adr/0012-verifier-from-a-bake-off.md) |
| 0013 | [PDFs are read for their text layer with pdf-extract](https://github.com/erdilatifi/lumen/blob/main/docs/adr/0013-pdf-text-with-pdf-extract.md) |
| 0014 | [Documents have revisions; spans name the revision they point into](https://github.com/erdilatifi/lumen/blob/main/docs/adr/0014-source-revisions.md) |
| 0015 | [Exact evidence: verbatim sentences and whole code lines skip the verifier](https://github.com/erdilatifi/lumen/blob/main/docs/adr/0015-exact-evidence-for-quotes-and-code-lines.md) |
| 0016 | [Pipeline configurations are searched offline by replaying recorded candidate lists](https://github.com/erdilatifi/lumen/blob/main/docs/adr/0016-offline-replay-pareto-search.md) |
| 0017 | [Relevance gate on supported claims, and a lexical correctness judge in the lab](https://github.com/erdilatifi/lumen/blob/main/docs/adr/0017-relevance-gate-and-correctness-judge.md) |
| 0018 | [Reader, editor and admin roles on API keys](https://github.com/erdilatifi/lumen/blob/main/docs/adr/0018-key-roles.md) |
| 0019 | [Commercially licensed default models](https://github.com/erdilatifi/lumen/blob/main/docs/adr/0019-commercial-default-models.md) (proposed) |
| 0020 | [The grounding combiner stays in the harness](https://github.com/erdilatifi/lumen/blob/main/docs/adr/0020-grounding-combiner-not-shipped.md) |
| 0021 | [The product combiner module ships without weights](https://github.com/erdilatifi/lumen/blob/main/docs/adr/0021-combiner-ships-inert.md) |
| 0022 | [The adapter rehearsal pack and the Fisher file](https://github.com/erdilatifi/lumen/blob/main/docs/adr/0022-adapter-rehearsal-pack.md) (proposed) |
| 0023 | [Shared learning starts as a signed local package, opt-in per claim](https://github.com/erdilatifi/lumen/blob/main/docs/adr/0023-shared-learning-local-side.md) (proposed) |
| 0024 | [A failed sentence gets two chances to become a supported one, and abstention is not touched](https://github.com/erdilatifi/lumen/blob/main/docs/adr/0024-evidence-based-repair.md) |
| 0025 | [A learned redaction detector may only add to the rules, and a configured one that fails stops the share](https://github.com/erdilatifi/lumen/blob/main/docs/adr/0025-redaction-detectors.md) |
| 0026 | [A tiered verifier with Lumen-trained models](https://github.com/erdilatifi/lumen/blob/main/docs/adr/0026-tiered-verifier.md) (proposed) |
| 0027 | [Collections belong to projects, projects belong to a workspace](https://github.com/erdilatifi/lumen/blob/main/docs/adr/0027-workspace-data-model.md) |
| 0028 | [The desktop app is a Tauri window that runs `lumen serve`](https://github.com/erdilatifi/lumen/blob/main/docs/adr/0028-desktop-window.md) |
| 0029 | [Updates are described by a signed `latest.json`](https://github.com/erdilatifi/lumen/blob/main/docs/adr/0029-signed-updates.md) |
| 0030 | [Keys of connections live in the keychain of the computer](https://github.com/erdilatifi/lumen/blob/main/docs/adr/0030-connection-keys-in-the-keychain.md) |
| 0031 | [A source is a place that stays connected, and a deleted file leaves search at once](https://github.com/erdilatifi/lumen/blob/main/docs/adr/0031-sources.md) |
| 0032 | [A checked sentence is linked to places in the documents, and a changed place makes it unchecked](https://github.com/erdilatifi/lumen/blob/main/docs/adr/0032-evidence-core.md) |
| 0033 | [What Lumen remembers about the user is a row with an origin and a level, and the store guards both](https://github.com/erdilatifi/lumen/blob/main/docs/adr/0033-user-memory.md) |
| 0034 | [The model proposes an action, fixed rules decide](https://github.com/erdilatifi/lumen/blob/main/docs/adr/0034-action-rules.md) |
| 0035 | [A repository belongs to a project, and only confirmed commands run without a question](https://github.com/erdilatifi/lumen/blob/main/docs/adr/0035-repository-projects.md) |
| 0036 | [What is prepared for teams, and what is not built](https://github.com/erdilatifi/lumen/blob/main/docs/adr/0036-team-boundary.md) |
| 0037 | [Tools of others are off, checked and named by us](https://github.com/erdilatifi/lumen/blob/main/docs/adr/0037-connected-tools.md) |
| 0038 | [A skill is text the user approved, and it gives no rights](https://github.com/erdilatifi/lumen/blob/main/docs/adr/0038-skills.md) |
| 0039 | [A person starts an agent task](https://github.com/erdilatifi/lumen/blob/main/docs/adr/0039-agent-tasks.md) |
