# Quickstart: Python

Call the verifier from Python, with no server and no port.

1. Install the package: `pip install lumen-verify`. The wheels for Linux x86_64 and aarch64, macOS arm64 and Windows x86_64 carry the `lumen` binary. On another platform, or from a checkout with `pip install ./sdk/python`, put a `lumen` binary on your `PATH` or set `LUMEN_BIN` to it.
2. Download the verifier once: `python -m lumen_verify pull nli-deberta-v3-xsmall`. From 0.2.0 you can skip this step: the first `check()` downloads it, unless `LUMEN_OFFLINE=1` is set.
3. Call it:

   ```python
   from lumen_verify import check

   report = check("The cache is flushed on stop.", ["The cache is flushed when the server stops."])
   print(report["status"], [s["verdict"] for s in report["sentences"]])
   ```

4. Reuse the process: later calls go to the same `lumen verify --stdio` sidecar, which holds the model: a peak of 455 to 489 MB with the default `nli-deberta-v3-xsmall` on long passages (`benchmarks/results/verify-baseline.md`).

`examples/python-check/run.sh` runs two calls and checks that one sidecar served both. Exceptions and timeouts are in `sdk/python/README.md`.
