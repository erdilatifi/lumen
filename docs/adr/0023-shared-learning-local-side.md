# 0023: Shared learning starts as a signed local package, opt-in per claim

Status: proposed (draft), 2026-12-16. Design: `docs/design/self-learning-engine.md`, section 9 and track S8.

## Context

A21 adds an opt-in shared dataset. The service that receives it (track S9) is a separate repository and does not exist. The local side has to be safe on its own: nothing may leave a deployment unless a person chose that exact text, and nothing that must not be trained on may be packaged.

## Decision

- **Default.** Every judgement is `local`. Sharing needs consent per claim from every person whose blind label counts towards its trusted label. The consent names the licence (`lumen-cda-1.0`, `crates/lumen-server/src/share/licence.md`) and is bound to a hash of the redacted text and label that were shown, so a changed text or label needs new consent.
- **Redaction** is pattern based (email addresses, URLs, phone, card, IBAN and national id numbers, long digit runs, IP addresses, keys, bearer tokens and private key blocks, user paths, UUIDs, handles, titled names) plus the terms the reviewer adds. Capitalised names are listed for the reviewer to redact (one click for all), not removed automatically. There is no model-based name recogniser; see Open points.
- **Only trusted claims are offered.** A label is trusted under the pessimistic acceptance rule of section 5.3 of the design. One reviewer without enough passed controls does not reach it, so the Share screen stays empty for that reviewer, says why and counts the reviewed claims that wait. Sharing an untrusted label would put noise into the shared set, so the rule is not relaxed for sharing. A consent given while a claim was trusted stays visible after it loses that status, so the reviewer can still withdraw it in the screen.
- **Rejected at packaging, and shown as blocked on the screen with the same reason:** claims without that consent; claims, traces or reviewer keys that name a source whose terms forbid training (Decido-1); claims whose text came from a model or system that the owner has not confirmed as allowed for training (below); claims that match an evaluation set of the deployment (eval cases, holdouts, and files registered with `lumen share eval-set add`) exactly or by 13 consecutive words; claims of collections marked `lumen share block`; claims already in a package or whose withdrawal is not yet written; claims whose evidence text is gone. The screen and packaging call the same function with the same policy, so they cannot disagree.
- **Provenance of the text.** A claim's key is the generator recorded on its trace (`provider/model`), or `external:<origin>` when the answer was written outside Lumen and only checked here. Text from a model or system is blocked until the owner runs `lumen share allow-generator KEY` (`openai` covers `openai/gpt-x`; `external` covers `external:api`). `none` (extractive answers) and `mock` need no confirmation. Lumen cannot read a hosted model's terms. Deciding whether those terms allow training, or whether the output is the reviewer's to license, is a legal decision and stays with the owner; the default is to refuse.
- **Package.** One JSON file: `format`, `payload` (a string), `public_key`, `signature`. The signature is Ed25519 over `lumen-commons-package/1`, a newline and the payload bytes. The key is made on first use in the data directory (`share.key`, mode 0600 on Unix; on Windows it relies on the profile's permissions). Records carry no local ids, source names, collection names or user ids; a record id is a hash of the public key, the claim id and how many times that claim was packaged before. The public key is a stable pseudonym of the deployment; the licence says so. A signature proves integrity and that the sender held the key, not who the sender is: a service has to pin a key when it first accepts one. `lumen share verify` reports whether the signer is this deployment's key.
- **Sending is not implemented.** `lumen share package` writes a file. The owner approves a batch by repeating the value `lumen share preview` printed for it.
- **Withdrawal** clears the consent and, for a packaged record, queues a signed withdrawal request that lists record ids. A ledger of packaged record ids outlives the claim. A withdrawal file lists each record once. Because a re-shared claim gets a new record id, an old withdrawal file replayed later cannot remove the new record.

## Consequences

- The checks are local and best effort. The service must repeat the deduplication against every evaluation set, including private ones, scan for personal data again and screen for poisoning; none of that is replaced by this.
- A redaction rule can miss personal data. The preview and the reviewer's terms are the last line of defence.
- A lost `share.key` means earlier records can no longer be withdrawn with a signature.
- The licence text is a draft without legal review. No package should be accepted by a service before that review.

## Open points

- **Model-based name recogniser.** The design names one. None is built, because it needs steps the build could not take: the owner's permission to download a small token-classification model; a pinned registry entry (revision and sha256, as for the other models); a licence check of the model and of the data it was trained on (some name-recognition training corpora restrict use to research, which ADR 0019 treats as disqualifying for the other models); and a measurement of its recall on a labelled dev set of redaction cases, with its CPU latency and memory on the 6 GB laptop. Until then, names are only suggested, and the reviewer sees the exact text before consent.
- **Terms of hosted models.** Whether a hosted model's terms allow its output to be used for training is a legal decision for the owner. The code refuses by default and records the owner's confirmation per generator.
- **Licence and trademark texts** (`licence.md`, `docs/legal/trademark-policy.md`) are drafts without legal review. No service may accept a package before that review.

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
