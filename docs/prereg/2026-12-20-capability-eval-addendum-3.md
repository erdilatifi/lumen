# Capability evaluation, addendum 3

Dated 2026-12-20. Written after the scored run 50022315527 and before any rerun. That run reported comparisons as matches although nothing was measured: H-C's arms were equal on every unit, and H-D and H-I could not separate theirs. PR #80 added the `no signal` outcome for a constant value or a statistic that is never for both arms. It holds no equivalent of the changes below. No margin, level, rival, seed, data, selection rule, pass rule or safety rule changes.

## C1. Identical pairs give no signal

`compare.no_signal` also returns a reason when every paired unit has equal values, including equal infinities: `every paired unit is identical for both arms`. Reason: PR #80 flags a value that is constant across all units, so two arms that are equal unit by unit but vary between units (H-C) were still read as a match.

## C2. No data is not measured

`compare.errors` of no values is NaN, not 0.0. A rival with a NaN value or selection score is listed as `not run (not measured)` and cannot be chosen as the best rival. A comparison whose Lumen value, difference or any bootstrap draw is NaN has no interval and is reported as `not run`, with a `not measured` reason. In H-F, a small-data cell with no measured value in either arm or in the retrieval order is left out of the harm rate, and an arm with no measured cell is not measured. In H-B, a vote variant with no trusted label is never chosen over one with a measured error. Reason: no data read as no errors, which is the best possible score of a lower-is-better metric.

## C3. 10,000 bootstrap draws

`stats.DRAWS` is 10,000, up from 1,000. Reason: at the strictest Holm level, 0.05 / 9, each tail of 1,000 draws holds about 3 draws.

## C4. Collections are resampled as clusters

H-C, H-D, H-F and H-I resample whole collections, with all seeds of a collection together, instead of single units. The stratification by seed in H-C, H-D and H-F is dropped, leaving one stratum. In H-D the cluster is the drift pair, the unit that recurs across seeds; its three pairs share no collection. H-I already has one unit per held-out collection, so its resampling does not change. Without clusters the resampling scheme is unchanged. Reason: the same collections recur across seeds and were resampled as if independent.

## What these changes can do to an outcome

They are meant to widen intervals, remove claims or add bootstrap precision, and none is chosen to create a win that the old code would not have shown. That is not a mathematical guarantee:

- A cluster interval is wider when units of one collection move together. It can be narrower if they do not.
- More draws remove Monte Carlo noise, which can move an interval end in either direction.
- Leaving out an unmeasured rival can change which rival is compared against. An unmeasured rival previously scored as error-free, so it was not a result either way.
- With three clusters (H-D) a cluster interval is coarse, and with a single cluster, as in a smoke run of H-D, it has no width. Smoke numbers are never quoted.

A rerun is read against this list: a new `beats` on H-C, H-D, H-F or H-I is reported together with the change that produced it.
