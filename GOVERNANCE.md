# Governance

## Roles

- **Maintainers** review and merge pull requests, cut releases and keep the [claims ledger](docs/claims-ledger.md) correct. The project has one maintainer today, the repository owner.
- **Contributors** are anyone who opens an issue or a pull request.

New maintainers are invited by the existing maintainers after a record of reviewed contributions. The list of maintainers is kept in this file.

## Decisions

- Day-to-day changes are decided in pull request review. One maintainer approval is enough to merge.
- Design changes that alter a public format (the `lumen-verify` report, the HTTP API, the pipeline config) or a published claim get an architecture decision record in [`docs/adr/`](docs/adr/) before the change merges.
- When maintainers disagree, the decision is written down in the issue or ADR with the reasons, and the repository owner decides.

## Claims and evidence

Every public number is a row in the [claims ledger](docs/claims-ledger.md) with its source file and label type. A change that adds or alters a number in the README, the book or the [method write-up](docs/method/paper.md) also changes the ledger row. CI runs `lumen-lab check-readme` and `lumen-lab method-tables --check` to hold the README and the method tables to the ledger and the committed data.

Targets are pre-registered in [`docs/prereg/`](docs/prereg/) before the data that tests them is read. A missed target stays reported as missed. Corrections to a claim are made in the ledger row and dated; they are not removed.

## Contributions

Contributions are accepted under the Apache-2.0 licence with a Developer Certificate of Origin sign-off on every commit; see [Sign-off](CONTRIBUTING.md#sign-off) in `CONTRIBUTING.md`. There is no contributor licence agreement.

## Conduct and security

The [code of conduct](CODE_OF_CONDUCT.md) applies to every project space. Vulnerabilities are reported privately as described in [`SECURITY.md`](SECURITY.md).

## Changing this document

Changes to this file go through a pull request and need maintainer approval.
