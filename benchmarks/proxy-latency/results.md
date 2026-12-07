# T11: proxy latency over a mock upstream

- Date: 2026-12-07
- Machine: Linux 7.0.0-1020-azure, x86_64, 4 logical CPUs
- Binary: `target/release/lumen`
- Verifier: nli-deberta-v3-xsmall, sha256 `3fac2500c45c75af42c7711de0d1b93d59577456100208be0dc1f9e8811946b6`
- Verifier threads: LUMEN_ONNX_THREADS unset, the lite profile default
- Proxy peak working set: 396 MB
- Workload: 8 passages of about 863 characters in `<sources>`, mock generation 2000 ms, 3 warm-ups, 30 requests per case

Times in ms. Added is the proxy minus the mock alone over the same transport: non-streaming for filter, streaming for annotate.

| Sentences | Case | p50 | p95 | Added p50 | Added p95 |
| --- | --- | --- | --- | --- | --- |
| 5 (5 checked) | mock direct | 2002 | 2002 |  |  |
| 5 (5 checked) | filter, total | 2012 | 2012 | 10 | 10 |
| 5 (5 checked) | mock direct, streaming | 2089 | 2091 |  |  |
| 5 (5 checked) | annotate stream, first byte | 41 | 42 |  |  |
| 5 (5 checked) | annotate stream, total | 2099 | 2102 | 11 | 10 |
| 20 (20 checked) | mock direct | 2002 | 2002 |  |  |
| 20 (20 checked) | filter, total | 2041 | 2042 | 39 | 40 |
| 20 (20 checked) | mock direct, streaming | 2272 | 2276 |  |  |
| 20 (20 checked) | annotate stream, first byte | 41 | 42 |  |  |
| 20 (20 checked) | annotate stream, total | 2308 | 2316 | 36 | 40 |
| 60 (60 checked) | mock direct | 2002 | 2002 |  |  |
| 60 (60 checked) | filter, total | 2117 | 2121 | 115 | 120 |
| 60 (60 checked) | mock direct, streaming | 2943 | 2948 |  |  |
| 60 (60 checked) | annotate stream, first byte | 4 | 4 |  |  |
| 60 (60 checked) | annotate stream, total | 3061 | 3066 | 118 | 118 |
