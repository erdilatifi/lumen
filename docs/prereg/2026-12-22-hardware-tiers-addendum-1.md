# Hardware tiers, addendum 1: the pins and the reference results (P0)

Dated 2026-12-22. Written before any recorded run of `2026-12-17-hardware-tiers.md`. It fills the pins that the preregistration asks for and changes no hypothesis, bar, level, seed, split, candidate or stopping rule.

## The two files

| File | SHA-256 |
| --- | --- |
| `benchmarks/tiers/pins.json` | `b603495ad986503adbbd9762f690e73c03013bbd0a609456978d1bd630b63ce8` |
| `benchmarks/tiers/candidates.json` | `13fd6c1b5166bf896d11fdb146f8e0b56a6400e73d953fb04b1b6c1293b7b901` |

Both hashes are of the committed bytes (LF line endings). Nothing in either file may change after the first recorded run.

`pins.json` leaves `revision` and `weights_sha256` of `xsmall` null on purpose. That base is the shipped one, and the code takes both values from `python/lumen_lab/adapter/model.py`: revision `a150876415327c80daeff35ca6f68f5ed8cf5c24`, weights `4e4fc4977f8d29d2a164255c8f69b9d6c158deeb309bb5e70445b94666ccd9e9`. They are fixed by this addendum in the same way.

## The rehearsal pack and the Fisher files

All five files come from one run of `tiers-linux`, 50926682632, at commit 43c20d4b73df77dc73a1d16b14428405dcca4294 (https://github.com/erdilatifi/lumen/actions/runs/50926682632). The run read no evaluation data. Each Fisher file uses 2,000 rows of the one pack.

| Item | Artifact | SHA-256 |
| --- | --- | --- |
| rehearsal pack (`rehearsal.jsonl.gz`) | `tiers-pack` | `090399cb1b2c83b017562f5a595ecadea9c41af1aa02c86e986175e99bc8bd0e` |
| Fisher file, `xsmall` | `tiers-fisher-xsmall` | `2ce623c559cf6b3aa508154e52e970f7dc67445fef6a7cbee8545d4d42eb55d6` |
| Fisher file, `small` | `tiers-fisher-small` | `ac01adce19b225d0e7f89b337a7c79c3765cbc1d1647c59499311fe77b2c1ab0` |
| Fisher file, `base` | `tiers-fisher-base` | `0674c7a2e5dad85dd68809c404abf6b012414b18545f0bea443394d4fd2b7213` |
| Fisher file, `large` | `tiers-fisher-large` | `a8a7a1f85bab177c18305032dcb8a201deee83113722f8c2e1d8d47d77b3d087` |

A second build cannot give these hashes, because the pack is built from sources that move and the Fisher files depend on the pack. GitHub deletes the artifacts on 2027-03-21. A run after that date needs a copy with the same hashes. ADR 0022 names a release asset for this, and no such copy exists yet. If the files are lost, a new build needs a new addendum, and that is only possible before the first recorded run.

## Reference results of the four weak points

| Weak point | Reference | Source |
| --- | --- | --- |
| H2 | mean eval BAcc 69.11 for the shipped verdicts, 58.75 for `l1-base`, 56.13 for `l1+l3` | `benchmarks/results/learnsim/linux-s7.json` at cd580a72b2307b12583fe588ec089a7391d8b5b0 |
| H3 | target 59.79; random sampling reaches it at 250 trusted labels per collection, active with audit never does | the same file and commit |
| H8 | mean labels saved 0.0, 95% interval [0.0, 0.0], 55 cells | `benchmarks/results/recipe/linux-h8.json` at d1f18e16aaf11f0b2713eeaefa6feca28739a964 |
| C15 | none: the rate quoted in the design has no committed file | HT4's own measurement is the reference, as the preregistration says |

H2 and H3 are the S7 run without a rehearsal pack. That is the run the preregistration names. A later run with a pack is in the same README and is not a reference here.

## Still open before a recorded run

- P1: the `lite` arm has not yet reproduced the three H2 numbers. This needs a dispatch of `tiers-linux`, and the arm runs without rehearsal files, as the recorded run did. An exact match is not certain: the labeller cap (commit 6a03672) came after the recorded run and leaves seed 4 with 4,978 trusted labels instead of 4,986. If the numbers differ, P1 is not met, and what follows needs its own addendum.
- P2: the two-run bit identity of the CPU trainer is not recorded.
- P3: no smoke run has timed the arms, so the cost cap is not set.
- P4: the Hugging Face token is not in Kaggle's secret store (owner). The CUDA path and the Kaggle kernel have never run.
