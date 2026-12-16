# 0022. The adapter rehearsal pack and the Fisher file

Status: proposed (S7); owner decision 6 of the self-learning design already allows the pack to ship

## Context

Design section 6.3 trains a per-deployment adapter of the shipped grounding checker with rehearsal and an elastic-weight penalty. Both need something the maintainers ship: a set of pairs to replay, and a Fisher diagonal for the base weights. The pack is the only text Lumen would distribute for training, so its licences and its format are fixed here.

## The pack

**Source.** The pairs of the third B-track build (`benchmarks/train/README.md`: program-joined sentences with filtered deletion negatives and number swaps). Its documents are:

| Source | Licence |
| --- | --- |
| Rust Book, Rust Reference | MIT or Apache-2.0 |
| rmcp | Apache-2.0 code, CC-BY-4.0 docs |
| English Wikinews | CC BY 4.0, CC BY 2.5, or public domain |

The design calls this "replaying the base model's own training data". That is not exact. `nli-deberta-v3-xsmall` was trained on SNLI and MultiNLI (ADR 0019); the B-track pairs are grounding pairs Lumen built to be commercially clean. SNLI is CC BY-SA 4.0, so sampling it would put a share-alike text set inside Lumen's releases. The pack therefore holds the B-track pairs only, and it holds the adapter near grounding behaviour, not near SNLI behaviour. The gate pack (G1) is what checks that the base behaviour survived.

That build passed its label check (at most one wrong label in 200, read by the model-building session, not by an independent person), and the model trained on it was not kept. Neither fact certifies the pairs beyond that check.

**Excluded, as in the B track.** ANLI, WiCE, tasksource, FactCG, MiniCheck and Bespoke data, Wikipedia, every AggreFact split, Decido-1 labels, any local user data and any Commons data.

**Rules the builder enforces.** `lumen-lab learn pack` refuses a row whose source is not in the allowlist above, keeps at most 20,000 pairs, and samples them per (source, label, construction) stratum in proportion to the stratum sizes with a fixed seed.

**Format `lumen-rehearsal/1`.** Two files.

- `rehearsal.jsonl.gz`: one object per line with `premise`, `claim`, `label` (1 supported, 0 not), `source`, `construction`. The gzip header carries no name and no time, so the same rows give the same bytes.
- `rehearsal.json`: `format`, `rows`, `sha256` of the gzip file, `seed`, `sources` (name and licence) and `strata` counts.

The trainer checks the format string and the hash before it reads a row.

**Distribution.** A release asset with an attribution file, never committed to the repository (generated text is not committed). Removing a source later means a new pack and a new Fisher file.

## The Fisher file

**What.** For each base weight tensor, the mean over pack pairs of the squared gradient of the log-likelihood of the pair's label, taken on the fp32 base model one pair at a time. It is computed once per release by the maintainers.

**Format `lumen-fisher/1`.** A safetensors file with one tensor per parameter name, same shape as the parameter, and metadata `format`, `model`, `revision`, `weights_sha256`, `pack_sha256` and `rows`. The trainer refuses a file whose weights hash is not the base it loaded. An adapter is eligible only when the file's `pack_sha256` is the hash of the pack it trained with.

**Use.** The penalty applies to the weights a mode trains. For LoRA the trained change of a target weight is the product `B A` times the scale, and both the elastic term and the L2 term are applied to that product.

## Consequences

- A release that changes the base checker must rebuild the Fisher file.
- Head-only and BitFit train without LoRA code; LoRA is about thirty lines in `lumen-lab`, so `peft` is not a dependency. The design names `peft`; this replaces it.
- Without a pack or a Fisher file the trainer still runs, records that the term was absent, and the artefact is not eligible to be promoted.
