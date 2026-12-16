# Lumen contributor data agreement (lumen-cda-1.0)

Status: draft. It has not had legal review.

You choose, claim by claim, what to share. Nothing is shared unless you give consent for that claim, and building a package sends nothing: it writes a file on your machine.

## What one shared record contains

- The claim text and the text of the evidence it was checked against, after redaction. You see exactly this text before you consent.
- The three-way label (supported, unsupported or contradicted) and its posterior probability.
- A coarse reliability bucket for the reviewers, not who they are.
- The id of the checker model, the id of this agreement and the time you consented.

It contains no source file names, links, collection names, user ids, key ids or question text.

A package also carries the public half of a signing key made on your machine. It stays the same for your deployment, so that contributions from one deployment can be told apart and a withdrawal can be checked. It names no person, but it links your contributions to each other.

## What you grant

For each record you consent to, you grant the Lumen project a perpetual, worldwide, royalty-free, non-exclusive licence to use it to train, evaluate and distribute models, and to redistribute the claim records themselves. You keep all your own rights in the text.

The project intends to release each frozen snapshot of the shared dataset under CDLA-Permissive-2.0, 18 months after it is frozen.

## What you confirm

- You have the right to share the text, and its terms do not forbid using it to train models.
- It holds no personal data, secrets or confidential information you are not allowed to publish. Redaction is a help, not a guarantee: read the preview.
- It is not copied from an evaluation or benchmark set.

## Withdrawal

You can withdraw consent for any record at any time. Lumen writes a signed withdrawal request on your machine for you to submit. A withdrawn record is removed from the next dataset version, and the model shard trained on it is retrained. Snapshots already published and models already distributed are not recalled.
