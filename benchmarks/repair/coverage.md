# Coverage of the repair intervals

`python benchmarks/repair/coverage.py --repeats 400 --draws 2000`, run from `python/`, seed 20261222. Simulated data: a judge that accepts 80% of supported and 30% of unsupported sentences, 150 labelled sentences per side, errors clustered by question. Each figure is the share of repeats in which the 97.5% interval (or, in the last column, the upper bound) held the true value. With 400 repeats a share near 0.975 has a standard error of about 0.008.

| Questions | Dropped | Wrong, drop | Wrong, repaired | Clustering | Gain | Gap | Gap upper bound |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 600 | 0.25 | 0.05 | 0.05 | weak | 0.973 | 0.985 | 0.995 |
| 600 | 0.25 | 0.05 | 0.05 | strong | 0.975 | 0.963 | 0.985 |
| 600 | 0.25 | 0.05 | 0.15 | weak | 0.965 | 0.963 | 0.985 |
| 600 | 0.25 | 0.05 | 0.15 | strong | 0.978 | 0.968 | 0.985 |
| 600 | 0.6 | 0.1 | 0.2 | weak | 0.970 | 0.973 | 0.993 |
| 600 | 0.6 | 0.1 | 0.2 | strong | 0.973 | 0.968 | 0.990 |
