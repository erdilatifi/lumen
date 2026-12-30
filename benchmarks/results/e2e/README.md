# End-to-end run with repair and redaction on

Run [51124946164](https://github.com/erdilatifi/lumen/actions/runs/51124946164) of the `e2e` workflow, commit `7e27d84c`, 2026-12-22. Raw output: [results.json](results.json). Harness: [run.py](../../next-level/e2e/run.py). Every check passed.

The runner had 4 vCPUs (AMD EPYC 9V74) and 15.6 GB of memory. The generator was `lumen mock-llm`, which copies sentences from the passages and adds one unsupported sentence. **No time here includes a real model's generation.** Figures come from one run.

## Latency, one request at a time

40 different questions on the Rust Book (111 documents, 1,724 chunks).

| | Median | p95 |
| --- | --- | --- |
| Whole request | 884 ms | 1,246 ms |
| Checking the sentences | 860 ms | 1,213 ms |
| Repair | 15 ms | 19 ms |
| Embedding the question | 5 ms | 11 ms |

Checking takes almost all of the time. The first question after a start took 2,766 ms, because models load on first use.

The added sentence was in no verified answer. Repair ran on all 40 and every attempt was discarded, so this run shows that repair fails safely. It does not show that repair helps.

## Concurrent requests

60 seconds each, eight repeating questions, so generation is mostly served from the cache.

| Concurrent requests | Requests per second | Median | p95 | Failed | Peak server memory |
| --- | --- | --- | --- | --- | --- |
| 1 | 1.07 | 885 ms | 1,189 ms | 0 of 65 | 580 MB |
| 4 | 1.20 | 3,383 ms | 4,137 ms | 0 of 75 | 586 MB |
| 16 | 1.18 | 13,681 ms | 15,703 ms | 0 of 80 | 598 MB |

More concurrent requests do not raise the throughput: one check already uses the machine, and the others wait. Memory grows by 18 MB from 1 to 16.

## Size

| | Ingest | Peak memory of the ingest | Query median |
| --- | --- | --- | --- |
| Rust Book, 111 documents, 1,724 chunks | 159 s | 817 MB | 884 ms |
| One document of 671 kB, 1,000 chunks | 66 s | 653 MB | 444 ms |
| 5,001 documents, 20,001 chunks | 1,291 s | 666 MB | 123 ms |

The last two rows repeat one question 5 and 20 times and check fewer or shorter sentences, so their query times cannot be compared with the first row. They show that one fact at the end of a long document, and one fact among 5,001 documents, are found.

## Redaction

One answer with a planted email address and phone number. Neither value was in the two share previews. No preview was given before a blind review. This is a check of the path, not a measure of recall.

## Failures

| Case | Result |
| --- | --- |
| The client leaves during an 8-second generation | the server is idle after 2 ms and keeps a trace marked failed |
| The generator is down | answers with quoted sources and names the fallback; normal answers return 0.81 s after the generator does |
| A model file is missing and cannot be downloaded | the server starts, the query names the file and the way to fix it |
| The disk is full | ingest stops with "database or disk is full"; queries still answer; ingest works once space is free |

The first case failed before this change: the server read the generator to its end after the client had left.
