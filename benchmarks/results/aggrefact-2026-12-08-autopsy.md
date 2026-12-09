# Error autopsy of M57 on LLM-AggreFact dev

System `lumen@47760a509a5a550230c445d2aa533b4d5d746234`, run 47952506041. 3626 wrong claims; 300 sampled in proportion to subset and score tercile (seed 0). Labels were assigned by a model that saw the claim, the gold label, the score and either the document or an excerpt of 550 to 1,100 characters of the sentences closest to the claim, with some claims also searched in the whole document; no owner check is included yet. A confident error has a score of at most 0.1 or at least 0.9. Shares are percentages with Clopper-Pearson 95% intervals, which cover sampling only and not labeller error.

| | all errors (n=300) | confident errors (n=209) | supported claims rejected (n=269) | unsupported claims accepted (n=31) |
| --- | ---: | ---: | ---: | ---: |
| fine label | 73.7 (68.3 to 78.6) | 71.3 (64.6 to 77.3) | 79.2 (73.8 to 83.9) | 25.8 (11.9 to 44.6) |
| ambiguous label | 15.3 (11.4 to 19.9) | 15.3 (10.7 to 20.9) | 13.8 (9.9 to 18.5) | 29.0 (14.2 to 48.0) |
| wrong label | 11.0 (7.7 to 15.1) | 13.4 (9.1 to 18.8) | 7.1 (4.3 to 10.8) | 45.2 (27.3 to 64.0) |
| label wrong or ambiguous | 26.3 (21.4 to 31.7) | 28.7 (22.7 to 35.4) | 20.8 (16.1 to 26.2) | 74.2 (55.4 to 88.1) |
| jointly supported claim (multi-hop, summary fusion) | 25.7 (20.8 to 31.0) | 28.2 (22.2 to 34.9) | 28.6 (23.3 to 34.4) | 0.0 (0.0 to 11.2) |
| multi-sentence claim failed by one weak sentence | 6.7 (4.1 to 10.1) | 7.7 (4.4 to 12.1) | 7.4 (4.6 to 11.2) | 0.0 (0.0 to 11.2) |
| paraphrase or abstraction | 45.3 (39.6 to 51.2) | 41.6 (34.9 to 48.6) | 43.5 (37.5 to 49.6) | 61.3 (42.2 to 78.2) |
| extrinsic addition (new entity, number, date) | 7.3 (4.7 to 10.9) | 7.7 (4.4 to 12.1) | 6.7 (4.0 to 10.4) | 12.9 (3.6 to 29.8) |
| swapped value or negation | 3.7 (1.8 to 6.5) | 3.3 (1.4 to 6.8) | 3.0 (1.3 to 5.8) | 9.7 (2.0 to 25.8) |
| temporal, unit or version mismatch | 0.3 (0.0 to 1.8) | 0.5 (0.0 to 2.6) | 0.4 (0.0 to 2.1) | 0.0 (0.0 to 11.2) |
| world knowledge needed | 1.3 (0.4 to 3.4) | 1.4 (0.3 to 4.1) | 1.5 (0.4 to 3.8) | 0.0 (0.0 to 11.2) |
| partial support | 4.3 (2.3 to 7.3) | 4.3 (2.0 to 8.0) | 3.3 (1.5 to 6.3) | 12.9 (3.6 to 29.8) |
| opinion or uncheckable statement | 4.0 (2.1 to 6.9) | 4.3 (2.0 to 8.0) | 4.5 (2.3 to 7.7) | 0.0 (0.0 to 11.2) |
| evidence far away in a long document | 1.3 (0.4 to 3.4) | 1.0 (0.1 to 3.4) | 1.1 (0.2 to 3.2) | 3.2 (0.1 to 16.7) |
