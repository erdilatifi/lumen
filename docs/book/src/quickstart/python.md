# Quickstart: Python

Call the verifier from Python, with no server and no port.

1. Install the package: `pip install lumen-verify`. From a checkout, before a release is on PyPI, `pip install ./sdk/python` installs it without the bundled binary.
2. Put the `lumen` binary on your `PATH`, or set `LUMEN_BIN` to it.
3. Download the verifier once: `lumen pull nli-deberta-v3-xsmall`.
4. Call it:

   ```python
   from lumen_verify import check

   report = check("The cache is flushed on stop.", ["The cache is flushed when the server stops."])
   print(report["status"], [s["verdict"] for s in report["sentences"]])
   ```

5. Reuse the process: later calls go to the same `lumen verify --stdio` sidecar, which holds the model: a peak of 455 to 489 MB with the default `nli-deberta-v3-xsmall` on long passages (`benchmarks/results/verify-baseline.md`).

`examples/python-check/run.sh` runs two calls and checks that one sidecar served both. Exceptions and timeouts are in `sdk/python/README.md`.
