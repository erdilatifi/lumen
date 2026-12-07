# Python SDK timings

- Date: 2026-12-07
- Binary: lumen 0.1.2, release build
- Verifier: nli-deberta-v3-xsmall
- Machine: Linux 7.0.0-1020-azure, x86_64, 4 logical CPUs
- Workload: one answer of 2 sentences against 2 passages, standard assurance
- Cold: first `check` in a fresh sidecar, which starts `lumen verify --stdio` and loads the verifier
- Warm: later calls to the same sidecar

| Case | Runs | Median | Min | Max |
| --- | --- | --- | --- | --- |
| Cold | 3 | 772 ms | 755 ms | 826 ms |
| Warm | 20 | 23 ms | 23 ms | 25 ms |
