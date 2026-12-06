# M48 capability checks

Run on 2026-12-06 on the M48 working tree (debug build of `lumen-cli`), Windows 11, AMD Ryzen 7 5700U, 5.8 GB RAM, with `HTTP_PROXY` and `HTTPS_PROXY` set to a dead port so any network use outside `--network` fails. Reproduce with:

```
cargo build -p lumen-cli
python benchmarks/m48/capabilities.py target/debug/lumen --out benchmarks/results/m48-capabilities.md --network
```

The script builds a seven-file corpus (one file per claimed format; `plain.txt` has CRLF line ends), asks one question per file with `--no-llm`, checks that every cited span equals the stored chunk text at its offsets and, for text formats, the source file with CRLF folded to LF, asks three questions the corpus cannot answer, and runs `lumen verify` in both assurance modes. Measured; no label is involved. n = 18 checks, one run.

| Check | Input | Result | Pass |
| --- | --- | --- | --- |
| ingest | 7 files: md, txt (CRLF), html, py, rs, docx, pdf | 7 documents | yes |
| cited answer from notes.md | what covers the shed roof | verdicts supported; spans match stored text True, LF source True | yes |
| cited answer from plain.txt | how many litres does the water heater hold | verdicts supported; spans match stored text True, LF source True | yes |
| cited answer from page.html | who planted the apricot tree | verdicts supported; spans match stored text True, LF source True | yes |
| cited answer from tool.py | what is the boiler target pressure | verdicts supported; spans match stored text True, LF source True | yes |
| cited answer from lib.rs | how many cycles is the latch spring rated for | verdicts supported,supported; spans match stored text True, LF source True | yes |
| cited answer from spec.docx | how thick is the attic insulation | verdicts supported; spans match stored text True, LF source True | yes |
| cited answer from chimney.pdf | what was the chimney relined with | verdicts supported; spans match stored text True, LF source True | yes |
| abstains | what colour is the garage door | no_evidence | yes |
| abstains | when was the Zorbulator calibrated | unmentioned_term | yes |
| abstains | what does fence_gate_v2 do | unmentioned_term | yes |
| verify --assurance standard | The water heater holds 400 litres. | contradicted | yes |
| verify --assurance standard | The water heater holds 190 litres. | supported | yes |
| verify --assurance exact | The water heater holds 190 litres. | uncertain | yes |
| verify --assurance exact | The water heater in the basement holds 190 litres and was serviced by Kovac Plumbing. | supported | yes |
| ingest | https://example.com/ | exit 0 | yes |
| ingest | https://github.com/octocat/Hello-World | exit 0 | yes |
| refuses a private address | http://127.0.0.1:9/page.html | exit 1 | yes |

Peak working set of the release binary on the same corpus, polled every 100 ms (a lower bound): `ingest` 99.5 MB, `ask --no-llm` 89.8 MB, `ask --no-llm --rerank` 123.0 MB.
