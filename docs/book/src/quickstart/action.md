# Quickstart: GitHub Action

Fail a pull request when the answers in a test file are not supported by their passages.

1. Commit a JSON or JSONL file of `lumen-verify/0.1` requests, such as `examples/cli-verify/answers.jsonl`.
2. Add a step to a workflow:

   ```yaml
   - uses: erdilatifi/lumen@v0.1.0
     with:
       input: answers.jsonl
       version: v0.1.0
       fail-on: unsupported_rate>0.10,contradicted>0
   ```

3. Pin the archive: set `sha256` to the checksum of the release archive for your runner, listed in the release's `SHA256SUMS.txt`. A replaced release then fails the step.
4. Read the summary table on the run page: one row per request with its status and verdict counts. The `reports` output is the path of the JSONL reports.
5. Use `assurance: exact` to release only verbatim quotes with no model download, or `high` to judge the uncertain band again with the larger cascade model.

The Action downloads the release archive, checks it against the release's `SHA256SUMS.txt`, caches the verifier with `actions/cache` and runs `lumen verify`. `examples/github-action/run.sh` tests the install step against a local release, once with a corrupted archive that must fail.
