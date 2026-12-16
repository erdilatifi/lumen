# 0023: Shared learning starts as a signed local package, opt-in per claim

Status: proposed (draft), 2026-12-16. Design: `docs/design/self-learning-engine.md`, section 9 and track S8.

## Context

A21 adds an opt-in shared dataset. The service that receives it (track S9) is a separate repository and does not exist. The local side has to be safe on its own: nothing may leave a deployment unless a person chose that exact text, and nothing that must not be trained on may be packaged.

## Decision

- **Default.** Every judgement is `local`. Sharing needs consent per claim from every person whose blind label counts towards its trusted label. The consent names the licence (`lumen-cda-1.0`, `crates/lumen-server/src/share/licence.md`) and is bound to a hash of the redacted text and label that were shown, so a changed text or label needs new consent.
- **Redaction** is pattern based (email addresses, URLs, phone, card, IBAN and national id numbers, IP addresses, keys and tokens, user paths, UUIDs, handles, titled names) plus the terms the reviewer adds. Capitalised names are listed for the reviewer to redact, not removed automatically. There is no model-based name recogniser.
- **Rejected at packaging:** claims without that consent; claims, traces or reviewer keys that name a source whose terms forbid training (Decido-1); claims that match an evaluation set of the deployment (eval cases, holdouts, files passed with `--eval-set`) exactly or by 13 consecutive words; claims of collections marked `lumen share block`; claims whose evidence text is gone.
- **Package.** One JSON file: `format`, `payload` (a string), `public_key`, `signature`. The signature is Ed25519 over `lumen-commons-package/1`, a newline and the payload bytes. The key is made on first use in the data directory (`share.key`). Records carry no local ids, source names, collection names or user ids; a record id is a hash of the public key and the claim id.
- **Sending is not implemented.** `lumen share package` writes a file. The owner approves a batch by repeating the value `lumen share preview` printed for it.
- **Withdrawal** clears the consent and, for a packaged record, queues a signed withdrawal request that lists record ids. A ledger of packaged record ids outlives the claim.

## Consequences

- The checks are local and best effort. The service must repeat the deduplication against every evaluation set, including private ones, scan for personal data again and screen for poisoning; none of that is replaced by this.
- A redaction rule can miss personal data. The preview and the reviewer's terms are the last line of defence.
- A lost `share.key` means earlier records can no longer be withdrawn with a signature.
- The licence text is a draft without legal review. No package should be accepted by a service before that review.

## Before any model trained on Commons data ships

A further ADR must record, for the dataset version used:

| Item | Value |
| --- | --- |
| Data licence | not yet |
| Consent counts (records, contributors, withdrawals) | not yet |
| Deduplication report against every evaluation set | not yet |
| Poisoning screen report | not yet |
| DPA certificate distribution | not yet |
| Release gate results | not yet |
