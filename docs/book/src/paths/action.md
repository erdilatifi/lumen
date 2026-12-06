# GitHub Action

The Action fails a workflow step when the answers in a committed file are not supported by their passages.

## What it checks

Every request in the `input` file, with `lumen verify`.

## Input

| Input | Meaning |
|---|---|
| `input` | A `lumen-verify/0.1` request as JSON, or JSONL with one request per line |
| `version` | The Lumen release tag; `latest` is not accepted |
| `sha256` | The SHA-256 of the release archive for the runner |
| `fail-on` | Comma-separated conditions that fail the step |
| `assurance` | `standard`, `high` or `exact` |
| `binary` | A path to an existing `lumen` binary; skips the download |

## Output

A summary table on the run page, one row per request. The `reports` output is the path of the JSONL reports and `exit-code` is the exit code of `lumen verify`.

## Presets

`assurance: exact` needs no model download. See [Paths](index.md#presets).

## Exit codes

The step fails when `lumen verify` exits non-zero; the codes are on the [command line path](cli.md#exit-codes). A checksum mismatch also fails the step.

## Limits

- The verifier is cached with `actions/cache` per version, runner and preset; the first run downloads it.
- The step runs in bash and needs `curl`, `sed`, `awk`, `sha256sum` or `shasum`, and `tar` or `unzip`. GitHub-hosted Linux, macOS and Windows runners and Git Bash include them all; it does not need `jq`. Release binaries exist for Linux x86_64, macOS arm64 and Windows x86_64; on another runner, give the step a binary you built with the `binary` input.

## Ledger rows

[21](https://github.com/erdilatifi/lumen/blob/main/docs/claims-ledger.md#claim-21), [29](https://github.com/erdilatifi/lumen/blob/main/docs/claims-ledger.md#claim-29), [38](https://github.com/erdilatifi/lumen/blob/main/docs/claims-ledger.md#claim-38).

Start with [Quickstart: GitHub Action](../quickstart/action.md).
