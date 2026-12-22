# Corpus certificate, addendum 1

Fixed on 2026-12-22, before any scored run. It changes the data file of [2026-12-22-corpus-certificate.md](2026-12-22-corpus-certificate.md) and adds a cap on pages. Everything else stays.

## Why

The dry run [51120318600](https://github.com/erdilatifi/lumen/actions/runs/51120318600) built the corpus from `dev.jsonl` and counted it without scoring anything: 1,947 pages have both a supported and a refuted claim, which gives 1,059 claims. That fills the pilot and 559 of the 1,500 calibration claims and leaves none for the test. By its own rule such a run does not count.

## Change

- The file is `train.jsonl` of the same revision instead of `dev.jsonl`. `dev.jsonl` is not used, and files named `test` are still never opened.
- After the seeded shuffle of the pages, only the first 6,000 are kept. With fewer pages all of them are kept. 6,000 pages give 3,261 claims, 1,261 of them for the test, and at most 163,050 reads, so the job's 350 minutes are enough if a read takes 110 ms or less on average. That is an estimate: the speed on this data has not been measured. A job that runs out of time does not count, and its scores are not read.

The sizes stay: pilot 500, calibration 1,500, test at least 1,000. The run does not count if the file cannot fill them.

## What this split is

VitaminC's train split was training data for candidate checkers of this project. The checker scored here is the default one, `nli-deberta-v3-xsmall`, whose card names SNLI and MultiNLI, and it was not trained on this split. The result says nothing about a checker that was.
