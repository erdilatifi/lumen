# m21-class-calibration

Per-class calibration of the shown-answer confidence on the rust dev tier, from trust run `m16-b` (rust-synth-300 and rust-learner-60, mock generator, verification on). Classes with fewer than 15 answered questions are pooled: below that size the 95% interval on accuracy is wider than ±0.25. Command: `lumen-lab slot-report --run m16-b --sets rust:rust-synth-300 rust:rust-learner-60`.

| Class | Answered | Correct | Mean confidence | ECE | Brier |
| --- | --- | --- | --- | --- | --- |
| factoid | 36 | 52.8% | 0.973 | 0.445 | 0.445 |
| other | 17 | 58.8% | 0.974 | 0.385 | 0.391 |
| procedural | 16 | 43.8% | 0.971 | 0.534 | 0.530 |
| pooled (comparison, multi_part) | 12 | 41.7% | 0.973 | 0.556 | 0.553 |
| all | 81 | 50.6% | 0.973 | 0.467 | 0.466 |
