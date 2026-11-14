# Scaling out

Lumen ships as one process with SQLite and an in-memory exact index. That is the right shape up to roughly a few hundred thousand chunks on one machine. This note describes how it would scale further. None of it is built.

| Pressure | First move | Next move |
| --- | --- | --- |
| More chunks than RAM for exact search | `LUMEN_VECTOR_BACKEND=qdrant` (already implemented and conformance-tested) with HNSW and scalar quantisation | Qdrant cluster with sharding by collection |
| More concurrent questions | Stateless `lumen serve` replicas behind a load balancer; per-key rate limits move from memory to Redis | Separate retrieval and answer services so retrieval scales on CPU and answers on LLM quota |
| Metadata write contention | SQLite WAL is fine for one writer; move `lumen-store` to Postgres (same schema, `sqlx`) | Read replicas for traces and experiments |
| Embedding and rerank cost | Micro-batching is in place; a dedicated inference server (Triton or TEI) with a GPU | Cache query embeddings across replicas |
| Ingestion of large corpora | Ingestion jobs already run in the background; put them on a queue (NATS or Postgres `SKIP LOCKED`) | Workers per source type |
| Observatory at 1M points | Server-side tiling of the projection by level of detail | Distil UMAP into a small network so any vector projects in under a millisecond |

What does not change: spans as the ground truth, the trace format, the eval harness and the gate. They are independent of where the vectors live.
