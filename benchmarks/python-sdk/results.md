# Python SDK timings

- Date: 2026-11-30
- Binary: lumen 0.1.0, debug build
- Verifier: nli-deberta-v3-xsmall
- Machine: Windows 11, AMD64 Family 23 Model 104 Stepping 1, AuthenticAMD, 16 logical CPUs
- Workload: one answer of 2 sentences against 2 passages, standard assurance
- Cold: first `check` in a fresh sidecar, which starts `lumen verify --stdio` and loads the verifier
- Warm: later calls to the same sidecar

| Case | Runs | Median | Min | Max |
| --- | --- | --- | --- | --- |
| Cold | 3 | 1574 ms | 1559 ms | 1601 ms |
| Warm | 20 | 39 ms | 38 ms | 44 ms |
