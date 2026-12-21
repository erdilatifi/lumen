# Hardware tier runs

Preregistration: `docs/prereg/2026-12-17-hardware-tiers.md`. Build brief: `docs/plans/2026-12-17-hardware-tiers-build.md`. A recorded run waits for the preconditions P0 to P4 of the preregistration.

## Commands

```
lumen-lab tiers smoke --tier <t> --out <file>          time and memory of one training, synthetic labels
lumen-lab tiers probe --out <folder>/probe.json        HT4: verdict flips under rare tokens, inference only
lumen-lab tiers arms  --tier <t> --base <dir> --pack <dir> --fisher <file> --out <folder>
lumen-lab tiers gates --tier <t> --base <dir> --pack <dir> --fisher <file> --out <folder>
lumen-lab capeval tiers --out <folder> --tiers lite workstation
```

`arms` writes `tier-<t>.json` (claim indices and verdicts, no text), `gates` writes `gates-<t>.json`, and `capeval tiers` writes `tiers.json`, which `capeval verdict` prints as the hardware tier table. A second run of the same arm saved as `tier-<t>-repeat.json` is checked for HT7. Both `arms` and `gates` log a dev read in `benchmarks/aggrefact/reads.jsonl`.

A comparison is void when the two records differ in split, data or seeds. HT5 (a) is `lumen-lab capeval conformance --checks HT5a`; HT6 is the serving refusal test and HT7 on the CPU is the bit identity test, both run by the `gates` job.

## CPU tiers

Run the `tiers-linux` workflow by hand with the commit to measure. It needs the repository secret `HF_TOKEN`. A base other than xsmall trains only when `pins.json` holds its Fisher file hash.

## GPU tiers

```
python benchmarks/tiers/kaggle.py --user <name> --slug lumen-tiers-workstation --commit <40 hex> --tier workstation --out <dir> --push
```

The kernel is private and reads `HF_TOKEN` from Kaggle's secret store (Add-ons, Secrets); attach it to the kernel before running. The token is never in the source or the outputs.
