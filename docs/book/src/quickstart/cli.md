# Quickstart: command line

Check answers you already have, from a file, with no server.

1. Install `lumen` with the install script, or download the archive for your platform from the [releases page](https://github.com/erdilatifi/lumen/releases) and put `lumen` on your `PATH` ([Installing and releases](../install.md)).
2. Download the verifier once: `lumen pull nli-deberta-v3-xsmall`.
3. Write one request per line, an answer and the passages it was written from, as in `examples/cli-verify/answers.jsonl`.
4. Run `lumen verify answers.jsonl --out reports.jsonl`. Each line of `reports.jsonl` gives every sentence a verdict and its evidence.
5. Add `--fail-on "unsupported_rate>0"` to make the command exit 1 when any sentence is unsupported, for a script or CI.

`examples/cli-verify/run.sh` runs these steps end to end. The report format is in [the HTTP API page](../api.md).
