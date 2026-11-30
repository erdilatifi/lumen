# Python

The `lumen-verify` package calls the verifier from Python, with no server and no port.

## What it checks

The same as the command line: each sentence of an answer against the passages given with it.

## Input

`check(answer, passages, question=None, assurance="standard", timeout=300.0)`. `passages` is a list of strings or of `{"id", "text"}` dicts. The `lumen` binary is taken from the platform wheel, else `LUMEN_BIN`, else `PATH`.

## Output

The `lumen-verify/0.1` report as a dict: `status` and one entry per sentence with its verdict and evidence.

## Presets

`assurance=` sets the preset per call. The package runs one `lumen verify --stdio` sidecar process and sends each call to it. See [Paths](index.md#presets).

## Errors

`VerifyError` is raised for a refused request, with `kind` and `message`; the sidecar keeps running. `LumenNotFound`, `SidecarTimeout` and `SidecarFailed` cover a missing binary, a timeout and a sidecar that dies twice. Details are in `sdk/python/README.md`.

## Limits

- The sidecar holds the model for the life of the process.
- The throughput of `lumen verify`, which the sidecar runs, is measured in [claim 21](https://github.com/erdilatifi/lumen/blob/main/docs/claims-ledger.md#claim-21) (measured).

## Ledger rows

[21](https://github.com/erdilatifi/lumen/blob/main/docs/claims-ledger.md#claim-21), [38](https://github.com/erdilatifi/lumen/blob/main/docs/claims-ledger.md#claim-38).

Start with [Quickstart: Python](../quickstart/python.md).
