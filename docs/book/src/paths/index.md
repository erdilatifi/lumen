# Paths

Lumen checks an answer against the passages it was written from. There are four ways to run that check. All four run the same verifier and write the same `lumen-verify/0.1` report, so a result from one path can be compared with a result from another.

| Path | Use it when | Page |
|---|---|---|
| Command line | You have answers in a file and want reports or a CI exit code | [Command line](cli.md) |
| OpenAI proxy | A client already calls an OpenAI-compatible API and should not change | [OpenAI proxy](proxy.md) |
| Python | A Python program checks answers one at a time | [Python](python.md) |
| GitHub Action | A pull request should fail when committed answers are not supported | [GitHub Action](action.md) |

Each page covers what the path checks, its input and output, the presets it takes, its exit or status codes, its limits, and the claims-ledger rows that bear on it. The steps to get started are in [Quickstart](../quickstart.md).

## Presets

Every path takes the same assurance preset.

| Preset | What it checks | Measured status |
|---|---|---|
| `standard` | Each sentence against its passages with the `xsmall` verifier | Sentence AUROC on the RAGTruth fit sample, human-labelled ([claim 38](https://github.com/erdilatifi/lumen/blob/main/docs/claims-ledger.md#claim-38)) |
| `high` | `standard`, then sentences in the uncertain band judged again by `nli-deberta-v3-small` | Better ranking on calibration, but not certifiable at either certificate level ([claim 50](https://github.com/erdilatifi/lumen/blob/main/docs/claims-ledger.md#claim-50), [claim 53](https://github.com/erdilatifi/lumen/blob/main/docs/claims-ledger.md#claim-53)) |
| `exact` | Only verbatim quotes, with context rules; no model | Registered target T10 missed, constructed ([claim 29](https://github.com/erdilatifi/lumen/blob/main/docs/claims-ledger.md#claim-29)) |

A certificate (`lumen certify sample --preset certified|high`) is a separate step that bounds the error rate of released answers. The `certified` level missed its registered target T9 on the lock split ([claim 58](https://github.com/erdilatifi/lumen/blob/main/docs/claims-ledger.md#claim-58)). See [Statistics and certificates](../statistics.md).
