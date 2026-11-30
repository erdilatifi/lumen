# Command line

`lumen verify` checks answers you already have, from a file, with no server.

## What it checks

Each answer is split into sentences. Each sentence gets a verdict (`supported`, `partial`, `unsupported`, `contradicted` or `uncertain`) and the passage span that backs it.

## Input

A JSON file with one `lumen-verify/0.1` request, or JSONL with one request per line. A request holds the answer and the passages it was written from; `examples/cli-verify/answers.jsonl` is a working example. Every line is checked before any is verified.

## Output

`--out reports.jsonl` writes one report per request. Without `--out`, a human view is printed. The report format is in [HTTP API, OpenAI and MCP](../api.md).

## Presets

`--assurance standard|high|exact` sets the preset for every request. `--certificate <file>` refuses to run when the certificate does not cover this configuration. See [Paths](index.md#presets).

## Exit codes

| Code | Meaning |
|---|---|
| 0 | Done, and no `--fail-on` term is true |
| 1 | A `--fail-on` term is true; the reports are still written |
| 2 | Input error; nothing is written |
| 3 | The verifier is not downloaded or does not load |
| 4 | `--assurance high` only: the cascade model does not fit in free memory |
| 5 | `--certificate` only: the certificate is stale, refused or does not load |

`--fail-on` takes comma-separated `metric>number` terms, such as `unsupported_rate>0.10,contradicted>0`. Every flag is listed on the [command line page](../cli.md).

## Limits

- Throughput and peak memory on a laptop CPU are measured in [claim 21](https://github.com/erdilatifi/lumen/blob/main/docs/claims-ledger.md#claim-21) (measured).
- `--assurance high` is slower; its run over the lock answers is measured in [claim 60](https://github.com/erdilatifi/lumen/blob/main/docs/claims-ledger.md#claim-60) (measured).
- A supported verdict means the passages back the sentence, not that the passages are true.

## Ledger rows

[21](https://github.com/erdilatifi/lumen/blob/main/docs/claims-ledger.md#claim-21), [29](https://github.com/erdilatifi/lumen/blob/main/docs/claims-ledger.md#claim-29), [38](https://github.com/erdilatifi/lumen/blob/main/docs/claims-ledger.md#claim-38), [50](https://github.com/erdilatifi/lumen/blob/main/docs/claims-ledger.md#claim-50), [53](https://github.com/erdilatifi/lumen/blob/main/docs/claims-ledger.md#claim-53), [60](https://github.com/erdilatifi/lumen/blob/main/docs/claims-ledger.md#claim-60), [61](https://github.com/erdilatifi/lumen/blob/main/docs/claims-ledger.md#claim-61).

Start with [Quickstart: command line](../quickstart/cli.md).
