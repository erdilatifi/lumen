# Citation rot audit, validation on real revisions

Pre-registered in `docs/prereg/2026-11-20-citation-audit.md`.

- Date: 2026-11-20
- Commit: 843ce23efde5200d83dfd77fde6864f760025175 (working tree had changes)
- Corpus manifest SHA-256: 8ef76b74ab04a8ad38004d807581a784b2904bc63b01c685d49b9fb1ea2cc1e2
- spans.jsonl SHA-256: 23032236c5e25d0b15510705ad03c8b45d9e6470afa38b163afc492ef556cc71
- pairs.jsonl SHA-256: 14236f99d7b06407d9166a574e186b6ba9a43cce4e99af3c64761f34009bf3a8
- Seed: 20261120
- Tier: not tiered; public revision corpus (M24), no eval-set case is read
- Labels: constructed (T0, T1, T4); T2 and T3 counted only, human labels pending
- Models: none; no learned model at any step

## Agreement with constructed verdicts

| Stratum | Agree | % | Wilson 95% |
| --- | --- | --- | --- |
| T0 | 361/361 | 100.0% | [98.9, 100.0] |
| T1 intact | 197/197 | 100.0% | [98.1, 100.0] |
| T1 moved | 1899/1899 | 100.0% | [99.8, 100.0] |
| T4 | 54/54 | 100.0% | [93.4, 100.0] |
| all scored | 2511/2511 | 100.0% | [99.8, 100.0] |

### Failures

None.

## Verdicts per stratum

| Stratum | intact | moved | changed | lost | missing | n |
| --- | --- | --- | --- | --- | --- | --- |
| T0 | 361 | 0 | 0 | 0 | 0 | 361 |
| T1 | 197 | 1899 | 0 | 0 | 0 | 2096 |
| T2 | 3 | 108 | 0 | 0 | 0 | 111 |
| T3 | 0 | 0 | 309 | 369 | 0 | 678 |
| T4 | 0 | 0 | 0 | 0 | 54 | 54 |

T2 and T3 are counted only: whether `moved`, `changed` or `lost` is right there needs the human labels.

## Rot rate per source (not intact)

| Source | Not intact | % | Wilson 95% |
| --- | --- | --- | --- |
| rmcp | 776/900 | 86.2% | [83.8, 88.3] |
| rust-book | 558/900 | 62.0% | [58.8, 65.1] |
| rust-reference | 805/900 | 89.4% | [87.3, 91.3] |
| rust-releases | 600/600 | 100.0% | [99.4, 100.0] |
| all | 2739/3300 | 83.0% | [81.7, 84.2] |

## Verdicts per unit kind

| Kind | intact | moved | changed | lost | missing |
| --- | --- | --- | --- | --- | --- |
| block | 275 | 970 | 174 | 202 | 29 |
| sentence | 286 | 1037 | 135 | 167 | 25 |

Context changed: 479/2568, 18.7%, [17.2, 20.2] of intact or moved citations.
Citations on renamed files, pointed at the N+1 path by the harness: 133.
