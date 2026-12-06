# T11: proxy latency over a mock upstream

- Date: 2026-11-30
- Machine: Windows 11, AMD64 Family 23 Model 104 Stepping 1, AuthenticAMD, 16 logical CPUs, 5.8 GB RAM
- Binary: `target/debug/lumen.exe`
- Verifier: nli-deberta-v3-xsmall, sha256 `3fac2500c45c75af42c7711de0d1b93d59577456100208be0dc1f9e8811946b6`
- Verifier threads: LUMEN_ONNX_THREADS unset, the lite profile default
- Proxy peak working set: 255 MB
- Workload: 8 passages of about 863 characters in `<sources>`, mock generation 2000 ms, 3 warm-ups, 30 requests per case

Times in ms. Added is the proxy minus the mock alone over the same transport: non-streaming for filter, streaming for annotate.

| Sentences | Case | p50 | p95 | Added p50 | Added p95 |
| --- | --- | --- | --- | --- | --- |
| 5 (5 checked) | mock direct | 2023 | 2031 |  |  |
| 5 (5 checked) | filter, total | 2082 | 2094 | 60 | 63 |
| 5 (5 checked) | mock direct, streaming | 2520 | 2540 |  |  |
| 5 (5 checked) | annotate stream, first byte | 47 | 56 |  |  |
| 5 (5 checked) | annotate stream, total | 2580 | 2610 | 60 | 70 |
| 20 (20 checked) | mock direct | 2021 | 2028 |  |  |
| 20 (20 checked) | filter, total | 2255 | 2286 | 234 | 258 |
| 20 (20 checked) | mock direct, streaming | 4014 | 5041 |  |  |
| 20 (20 checked) | annotate stream, first byte | 18 | 37 |  |  |
| 20 (20 checked) | annotate stream, total | 4256 | 5205 | 242 | 164 |
| 60 (60 checked) | mock direct | 2024 | 2031 |  |  |
| 60 (60 checked) | filter, total | 2714 | 2753 | 691 | 721 |
| 60 (60 checked) | mock direct, streaming | 12332 | 14100 |  |  |
| 60 (60 checked) | annotate stream, first byte | 20 | 40 |  |  |
| 60 (60 checked) | annotate stream, total | 16167 | 16745 | 3835 | 2645 |
