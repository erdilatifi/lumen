# Addendum 1 to the Stage 7b full-input preregistration

Written on 2026-12-22, after an independent review of `2026-12-21-stage-7b-full-inputs.md` and its code, before any scored run and before any score of the adapter arm on full inputs. No hypothesis, arm, bar, test or sample size changes.

## The log check finds no repeat

The preregistration expects `lumen-lab experiments check` to report `E0012` and `E0014` as repeats. It cannot. Both rows come from the backfill and have no `config`, `data` or `model`. The check reports a repeat only for a rejected row with the same config fingerprint, and a possible repeat only for a row with the same `data` and `model`, so it reports neither row, and `--rerun-of` is refused. The check still runs before the scored run and still blocks a repeat of any row that has a config.

The rerun is recorded by hand instead. The row that the result PR adds sets `change` to `rerun of E0012 and E0014` and `prereg` to this file's preregistration. The draft that the job saves leaves both fields empty.

## H5 when a collection-seed has no defined BAcc

The preregistration names this case for H2 only. For H5: at least one collection-seed of `l1+l3` above the 0.05 cap is a loss, as written, whether or not every BAcc is defined. Otherwise, if any collection-seed of any arm has no defined BAcc, H5 is inconclusive, because the mean BAcc comparison is not defined on the full set.

## Where the run starts

The scored run is dispatched from `main` only, after this work is merged. Only `main` holds the backfilled log the check reads, and the draft row's id comes from that log. The job refuses any other ref.
