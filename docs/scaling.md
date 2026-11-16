# Scaling

Lumen runs as one process with SQLite, a tantivy keyword index and an exact int8 vector index held in memory. This note gives what that shape was measured to handle on one laptop, what it is expected to handle beyond that and why, and how it would grow further.

## Measured: one million chunks on a 5.8 GB laptop

One collection was grown in three steps to 999,600 chunks on a Windows laptop with an 8-core Ryzen 7 5700U and 5.8 GB of RAM, with other programs running. Each step was ingested with `lumen ingest`, then the server was started on the result and 100 retrieval queries were sent through `POST /v1/retrieve` with `k = 10`.

- **Corpus:** generated text, 4,200 words per document drawn from a 60,000-word Zipf vocabulary, about 28 chunks per document with the default chunker (256 tokens). 200 sentences with unique terms were planted in the first step to serve as queries.
- **Embedder:** `hash-384`, a deterministic hashing embedder with the same dimension as the default `bge-small-en-v1.5`. It keeps the runs fast enough to repeat and leaves every storage and search cost the same as the default; it is not semantic, so it says nothing about answer quality.

| Chunks | Documents | Text | Ingest rate | Ingest peak memory | On disk | Server memory | First query | p50 | p95 | Dense search (median) | Keyword search (median) |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 126,000 | 4,500 | 141 MB | 1,164 chunks/s | 98 MB | 1.1 GB | 78 MB | | 45 ms | 65 ms | 20 ms | 1.0 ms |
| 378,000 | 13,500 | 422 MB | 1,016 chunks/s | 330 MB | 3.2 GB | 165 MB | 1.7 s | 80 ms | 108 ms | 54 ms | 0.7 ms |
| 999,600 | 35,700 | 1.12 GB | 896 chunks/s | 911 MB | 8.5 GB | 428 MB | 3.1 s | 135 ms | 163 ms | 107 ms | 0.6 ms |

Ingest rate is for the chunks added in that step. Memory is private (committed) memory; the first row records the working set only. The server reached `/health` in 0.4 s at 378,000 chunks and 0.7 s at a million; the first query is slower because the indexes are opened on first use. Every planted sentence was in the top 10 at every size. The share at rank 1 fell from 23% to 6%, which reflects the hashing embedder and the 200 near-identical planted sentences rather than ranking quality.

What the numbers show:

- **Dense search is linear,** at about 107 ns per chunk. It is the only stage that grows; keyword search stays near 1 ms.
- **Server memory is the int8 vector codes** (384 bytes per chunk) plus the keyword index's working set: 428 MB at a million chunks.
- **Disk is about 8.5 KB per chunk:** 1.5 GB of float vectors in `vectors.f32` (1,544 bytes per chunk), 0.4 GB of keyword index, and the rest in `lumen.db`, which keeps each document's text, its chunks and an embedding cache.
- **Ingest memory grows with the collection,** to 911 MB at a million chunks, because the vector index being written is also held in memory.

## What changed to get there

Before these measurements, ingest read every file of a folder into memory before chunking, the keyword index was committed once at the end, and several routes loaded every chunk of an index to serve one page. Now:

- folders are read one file at a time, and files that are too large or unreadable are listed in the report;
- chunks are embedded and written in batches of 256, with the keyword index committed every 50,000 chunks, so an interrupted ingest keeps its work and a re-run skips documents already in both indexes;
- the chunk listing is paged in SQL, and the Observatory projects a sample of at most 20,000 points;
- the vector file is read with a buffered reader at start-up instead of being loaded whole.

## Beyond a million chunks

These are extrapolations from the table, not measurements. They assume the same 384-dimension embedder, the same 256-token chunks and the linear costs above.

| Chunks | Dense search | Vector codes in RAM | Disk |
| --- | --- | --- | --- |
| 1 million | 0.1 s (measured) | 0.4 GB | 8.5 GB |
| 5 million | about 0.55 s | about 2 GB | about 43 GB |
| 10 million | about 1.1 s | about 4 GB | about 85 GB |

On this laptop, then, a few million chunks remain usable for search, and around 5 million the exact scan passes half a second per question. Past that, `LUMEN_VECTOR_BACKEND=qdrant` moves vectors to Qdrant with HNSW, which is already implemented and passes the same conformance tests.

In documents: a page of prose or a short article is 3 to 5 chunks, so a million chunks is roughly 200,000 to 330,000 such documents, or about 2,000 books the size of *Moby-Dick* (about 1,200 chunks each).

## What does not transfer from the hashing embedder

Storage and search costs do, because `bge-small-en-v1.5` has the same dimension. Ingest speed does not: on this laptop the real embedder runs on the CPU at about 5.7 chunks per second (the Rust Book: 111 files, 1,724 chunks in 300 s, peak 679 MB, with about 0.6 GB of RAM free), so a million chunks would take about two days of embedding. Large collections need either patience, a GPU inference server, or ingest spread over several runs, which the resumable ingest supports.

## Known costs not yet changed

- The vector search is a brute-force scan over every chunk.
- `GET /v1/indexes/{id}/vectors` builds the whole export in memory, about 1.5 GB at a million chunks.
- The SQLite embedding cache keeps a second copy of every vector, about 1.5 KB per chunk.
- Ingest holds the growing vector index in memory, so its peak grows with the collection.

## Scaling out

How it would grow past one machine. Only the first move in the first row is built.

| Pressure | First move | Next move |
| --- | --- | --- |
| More chunks than exact search can scan | `LUMEN_VECTOR_BACKEND=qdrant` (already implemented and conformance-tested) with HNSW and scalar quantisation | Qdrant cluster with sharding by collection |
| More concurrent questions | Stateless `lumen serve` replicas behind a load balancer; per-key rate limits move from memory to Redis | Separate retrieval and answer services so retrieval scales on CPU and answers on LLM quota |
| Metadata write contention | SQLite WAL is fine for one writer; move `lumen-store` to Postgres (same schema, `sqlx`) | Read replicas for traces and experiments |
| Embedding and rerank cost | Micro-batching is in place; a dedicated inference server (Triton or TEI) with a GPU | Cache query embeddings across replicas |
| Ingestion of large corpora | Ingestion jobs already run in the background, in batches, and resume; put them on a queue (NATS or Postgres `SKIP LOCKED`) | Workers per source type |
| Observatory at 1M points | The projection already samples 20,000 points; tile it on the server by level of detail | Distil UMAP into a small network so any vector projects in under a millisecond |

What does not change: spans as the ground truth, the trace format, the eval harness and the gate. They are independent of where the vectors live.
