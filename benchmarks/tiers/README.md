# Hardware tier runs

Preregistration: `docs/prereg/2026-12-17-hardware-tiers.md`. Build brief: `docs/plans/2026-12-17-hardware-tiers-build.md`. The pins are fixed by `docs/prereg/2026-12-22-hardware-tiers-addendum-1.md` (P0). A recorded run waits for the preconditions P1 to P4 of the preregistration (see "Preconditions").

## Commands

```
lumen-lab tiers smoke --tier <t> --out <file>          time and memory of one training, synthetic labels
lumen-lab tiers probe --out <folder>/probe.json        HT4: verdict flips under rare tokens, inference only
lumen-lab tiers fetch-base --tier <t> --base <dir>     download a pinned base and check its hashes
lumen-lab tiers arms  --tier <t> --base <dir> --pack <dir> --fisher <file> --out <folder>
lumen-lab tiers gates --tier <t> --base <dir> --pack <dir> --fisher <file> --out <folder>
lumen-lab capeval tiers --out <folder> --tiers lite workstation
```

`arms` writes `tier-<t>.json` (claim indices and verdicts, no text), `gates` writes `gates-<t>.json`, and `capeval tiers` writes `tiers.json`, which `capeval verdict` prints as the hardware tier table. A second run of the same arm saved as `tier-<t>-repeat.json` is checked for HT7. Both `arms` and `gates` log a dev read in `benchmarks/aggrefact/reads.jsonl`.

A comparison is void when the two records differ in split, data or seeds. HT5 (a) is `lumen-lab capeval conformance --checks HT5a`; HT6 is the serving refusal test and HT7 on the CPU is the bit identity test, both run by the `gates` job.

## Preconditions

`preconditions.json` holds one entry for each of P1 to P4: null, or the date and the evidence (run id or result file). All four are null today. Until P1 to P3 have evidence, `arms`, `gates`, `probe`, `run` and `capeval adapter --tier` refuse to start, and so do the dispatched jobs. A GPU run needs P4 as well. Two things may run earlier because they produce the evidence: the `lite` arm on a CPU (P1) and `smoke` (P3). The two-run identity test (P2) runs in `adapter-linux`.

The `lite` arm must reproduce the recorded H2 numbers, and the recorded run used no rehearsal files. So `arms` and `gates` at `lite` take no `--pack` and no `--fisher`, and refuse them.

## Envelopes

A CPU run of `arms` or `gates` works only inside the memory and CPU limits of its tier and refuses otherwise. `benchmarks/tiers/enveloped.sh <t> <kind> <record.json> <command...>` runs a command under `benchmarks/capeval/capped.sh --tier <t>` (Linux with systemd). A run killed at the memory limit, or a GPU run that is out of memory, is recorded as `does_not_fit`; it is not retried with smaller settings, and `capeval tiers` counts that tier as not run.

## Rehearsal files

The pack is built from moving sources and the Fisher file from the pack, so a second build has other hashes. They are built once, by the `rehearsal` and `fisher` jobs of `tiers-linux`, in a pull request that changes `pins.json` while a `fisher_sha256` is null. No evaluation data is read. `pins.json` then names that run (`rehearsal.run_id`), the pack hash and the four Fisher hashes, and every later run downloads those files and checks the hashes. GitHub keeps the artifacts for 90 days; after that the files must come from a copy with the same hashes.

## CPU tiers

Run the `tiers-linux` workflow by hand with the commit to measure. It needs the repository secret `HF_TOKEN` and a pinned rehearsal run. Its `ready` job reads `preconditions.json` at the dispatched branch first: today only `lite` arms can start, and `gates` and `probe` are skipped.

## GPU tiers

```
python benchmarks/tiers/kaggle.py --user <name> --slug lumen-tiers-workstation --commit <40 hex> --tier workstation --rehearsal <name>/<rehearsal> --out <dir> --push
```

Upload the tier's pinned pack and Fisher file as a private Kaggle dataset first and name it with `--rehearsal`. The kernel is private and reads `HF_TOKEN` from Kaggle's secret store (Add-ons, Secrets); attach it to the kernel before running. The token is never in the source or the outputs. `--smoke` writes the P3 kernel instead: it times two synthetic trainings and reads no token and no gated text. `--push` without `--smoke` is refused until P1 to P4 have evidence.
