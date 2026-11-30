# Phase 10b: packaging, configuration and the ways in

Source: `docs/strategy/roadmap.md` §6 Phase 10. Stage 10a (the proxy) has its own spec. Pass 2, revised after the review at the end of this file.

## Problem

Lumen already verifies answers from the CLI, the server and the proxy. A new user still has to learn which environment variables exist, which profile the machine got, whether the verifier model is downloaded, and how to call the verifier from Python or CI. Each of the four ways in (CLI, proxy, Python, CI) should work in five minutes, and when it does not, one command should say why.

## Requirements

R1. `lumen.toml`.
- Read from `--config FILE`, else `LUMEN_CONFIG`, else `./lumen.toml` when it exists. A file named by the flag or the variable that does not exist is an error (exit 2). A missing `./lumen.toml` is not.
- Keys map one to one onto existing variables, so every subcommand gets them without new plumbing:

| Key | Variable | Type |
|---|---|---|
| `profile` | `LUMEN_PROFILE` | string: `lite`, `standard`, `workstation`, `server` |
| `data_dir` | `LUMEN_DATA_DIR` | string |
| `configs_dir` | `LUMEN_CONFIGS_DIR` | string |
| `pipeline` | `LUMEN_PIPELINE` | string |
| `llm_provider` | `LUMEN_LLM_PROVIDER` | string |
| `host` | `LUMEN_HOST` | string |
| `cpu_budget` | `LUMEN_CPU_BUDGET` | integer, 1 to 256 |
| `onnx_threads` | `LUMEN_ONNX_THREADS` | integer, 1 to 256 |

- Grammar, a TOML subset: one `key = value` per line; bare keys; basic strings in double quotes with `\\` and `\"` escapes; integers; blank lines and `#` comments, also after a value; UTF-8 with an optional BOM; LF or CRLF. Tables, arrays and other value types are errors. A duplicate key is an error.
- Every error names the file, the line and the key (exit 2): unknown key, wrong type, out of range, duplicate, syntax.
- Secrets are not keys. `upstream_api_key`, `proxy_token` and any key ending in `_key` or `_token` get the error "secrets do not belong in lumen.toml; set the variable in the environment".
- Precedence, applied in this order, each source setting only variables still unset: flag, process environment, `lumen.toml`, `.env`, then the built-in default (`auto` for the profile, picked from hardware). The source of each variable is recorded in one map when it is set.

R2. Presets. `profile` is the preset: `lite`, `standard`, `workstation`, `server`, as today. `lumen init --preset NAME` writes `./lumen.toml` with that profile and a comment line per other key showing its default, and refuses to overwrite an existing file (exit 2). No second preset system is added.

R3. `lumen config show [--json]` prints each key from R1 with its value and source: `flag`, `env`, `lumen.toml`, `.env`, `auto` or `default`. It also prints the config file path or `none`. For `LUMEN_UPSTREAM_API_KEY` and `LUMEN_PROXY_TOKEN` it prints only `set` or `unset`.

R4. `lumen doctor [--json]` runs checks and prints one line each: `ok`, `warn` or `fail`, with the fix for anything not ok. Exit 0 when nothing fails, 1 when a check fails.
- `config`: the config file parses (R1).
- `profile`: the profile, its source, the RAM and cores it saw.
- `data_dir`: exists or can be created, and is writable.
- `verifier`: the verifier model of the active pipeline is downloaded. Missing is `fail` with the fix `lumen pull <model>`.
- `cascade`: the cascade model is downloaded; missing is `warn` (only `--assurance high` needs it).
- `memory`: available RAM below 1 GiB is `warn`, since the verifier model and its runtime need about that much.
- `proxy`: `LUMEN_UPSTREAM_API_KEY` and `LUMEN_PROXY_TOKEN` both set and equal after trimming is `fail` (the proxy refuses to start then).
- No check calls the network.

R5. `lumen verify --stdio`. Reads one `lumen-verify/0.1` request per line from stdin and writes one line per request to stdout, flushed after each line: the report, or `{"error": {"kind", "message"}}` for a bad line, after which it keeps reading. The verifier loads once, on the first request. At end of stdin it exits 0. It opens no port.

R6. The `lumen-verify` Python package (`sdk/python/`).
- `from lumen_verify import check; report = check(answer, passages, question=None, assurance="standard", timeout=300.0)`. `passages` is a list of strings (ids `p1`, `p2`, ...) or of `{"id", "text"}` dicts. The return value is the report as a dict.
- The binary is found at `lumen_verify/bin/lumen[.exe]` inside the package, else `LUMEN_BIN`, else `lumen` on `PATH`. None found raises `LumenNotFound` naming the three places.
- The first `check()` in a process starts one sidecar, `lumen verify --stdio`, over pipes. Later calls reuse it; a lock serialises calls from several threads. Because the sidecar talks over pipes, there is no port, no token and nothing another user or a browser can reach. When the Python process dies, the pipe closes and the sidecar exits at end of stdin.
- A call that gets no line within `timeout` seconds kills the sidecar and raises `SidecarTimeout`. The first call's timeout covers the model load.
- A sidecar that has exited is restarted once on the next call. If the restarted one exits before answering, `SidecarFailed` is raised with the last 20 lines of its stderr. The restart allowance resets after a successful call.
- An `{"error": ...}` line raises `VerifyError` with its kind and message; the sidecar keeps running.
- Runtime dependencies: none.
- Each Python process holds one verifier model (about 1 GB on the lite profile). Two processes hold two. The README says so.
- Wheels with the binary inside are built per platform by CI from the release archives; publishing to PyPI is an owner step.

R7. Cold and warm timings. `benchmarks/python-sdk/run.py` measures, on one machine and one binary, the first `check()` in a fresh process (cold: sidecar start and model load) and the next 30 calls (warm), for a 5-sentence answer over 3 passages, over 5 fresh processes. It writes `results.md` with date, machine, binary and p50/p95 for cold and warm. The numbers go into `docs/claims-ledger.md` as `measured`, with the binary build (release or debug) in the label. They are recorded, not gated.

R8. The GitHub Action (`action.yml` at the repo root, composite, with the install step in `action/install.sh`).
- Inputs: `input` (JSON or JSONL path, required), `fail-on` (default `unsupported_rate>0`), `assurance` (default `standard`), `version` (release tag, required; no `latest`, so runs are reproducible), `sha256` (optional expected archive checksum), `binary` (path to an existing binary; skips the download).
- Install: download the archive for the runner's OS and architecture and the release's `SHA256SUMS.txt`, check the archive against it, and against `sha256` when given (a value pinned in the user's own workflow, so a replaced release cannot match). A mismatch fails the step. The base URL is `LUMEN_RELEASE_BASE` when set (tests use a `file://` directory), else the GitHub release URL.
- Model: `lumen pull` for the verifier, cached with `actions/cache` keyed on `version`, OS and architecture.
- Run: `lumen verify INPUT --fail-on ... --out reports.jsonl`; a summary table (verdict counts per request) goes to `$GITHUB_STEP_SUMMARY`; the step exits with `lumen verify`'s code.
- Outputs: `reports` (path) and `exit-code`.

R9. Examples. Each way in has a directory under `examples/` with a `run.sh` that exits 0 on success, and a CI job runs all of them on Linux with a debug build and the mock upstream (no hosted LLM, no secrets):
- `examples/cli-verify/`: `lumen verify` on a JSONL file with one supported and one unsupported answer; `--fail-on` asserted both ways.
- `examples/proxy-openai/`: mock upstream, proxy, the unmodified `openai` SDK; asserts `X-Lumen-Status: verified`.
- `examples/python-check/`: `check()` twice in one process; asserts one sidecar.
- `examples/github-action/`: `action/install.sh` against a `file://` release directory built from the debug binary, once with a good archive and once with a corrupted one that must fail; then the Action's run step.
- `examples/score-external/` stays as it is.

R10. Quickstarts. One page per way in under `docs/book/src/quickstart/` (`cli.md`, `proxy.md`, `python.md`, `action.md`), each five steps or fewer. A test checks each page: every `examples/...` path it names exists, and every `lumen <word>` it names is a real subcommand. A LangChain page shows `ChatOpenAI(base_url=...)` through the proxy; it is not run in CI, and says so.

R11. TLS recipe (`docs/book/src/tls.md`). Lumen does not terminate TLS. The recipe puts Caddy in front of `lumen proxy` or `lumen serve`: lumen on loopback, Caddy on 443 with a public certificate, `--allow-host` set to the public name because Caddy forwards the original `Host`. A compose file under `deploy/tls/` runs it; the page states it is tested by owner run only.

## Design

- `crates/lumen-cli/src/settings.rs`: the R1 parser (the workspace has no TOML crate and the subset is small), the source map, R3.
- `crates/lumen-cli/src/doctor.rs`: one function per check returning `Check { name, status, detail, fix }`.
- `crates/lumen-cli/src/main.rs`: `--config` (global), `Config { Show }`, `Doctor`, `Init`; `verify --stdio`.
- Load order in `main`: record which variables the process set; apply `lumen.toml`; apply `.env`; then the existing profile resolution. A profile from the file thus takes the existing "config" path.
- `sdk/python/`: `pyproject.toml` (hatchling, no runtime deps), `lumen_verify/__init__.py`, `lumen_verify/_sidecar.py`, `tests/`.
- `action.yml`, `action/install.sh`, `examples/*/run.sh`, `.github/workflows/ci.yml` job `examples`.
- `docs/book/src/quickstart/*.md`, `langchain.md`, `tls.md`, `deploy/tls/`.

## Tests

- T1 settings: precedence including a `lumen.toml` versus `.env` conflict; each grammar case (comment after value, CRLF, BOM, escapes); unknown key; wrong type; out of range; duplicate; secret key; missing named file.
- T2 `config show --json`: sources for a file-set, an env-set and a default key; a set secret shows `set` only.
- T3 `doctor --json` with an empty temp model dir: `verifier` fails with the fix, exit 1; equal proxy secrets: `proxy` fails.
- T4 `verify --stdio`: two requests give two report lines; a bad line gives an error line and the next request still answers; end of stdin exits 0.
- T5 Python: two calls start one sidecar; a killed sidecar is restarted once; a second death raises `SidecarFailed`; a timeout raises `SidecarTimeout`; `LumenNotFound` names three places. Uses the debug binary through `LUMEN_BIN`.
- T6 the examples job (R9), including the corrupted archive.
- T7 the quickstart check (R10).

## Owner items

- Publishing the wheels to PyPI and the Action to the Marketplace (accounts, names, tokens).
- Running `deploy/tls/` with a real domain and certificate.

## Review

Pass 1 (Elephant, the author, with the code in view):

1. Issue: the sidecar stopped only "at exit". Why: `atexit` does not run when the process is killed. Scenario: a notebook kernel is killed and a server holding 1 GB keeps running on a 6 GB laptop. Change: the sidecar reads stdin and exits at its end.
2. Issue: `lumen.toml` could hold the upstream key. Why: config files get committed. Scenario: a team pushes `lumen.toml` with the key. Change: secrets are not keys.
3. Issue: the Action downloaded a binary without a check. Why: it runs with repository secrets in scope. Scenario: a tampered asset runs with `GITHUB_TOKEN`. Change: checksum verification.
4. Issue: a second preset system (`fast`, `balanced`, `strict`). Why: profiles already are presets and assurance is per request. Scenario: `preset = "strict"` with `profile = "lite"`, and nobody can tell which wins. Change: `profile` is the preset.

Pass 2 (Goldfish, a fresh reader given only this file):

1. Issue: the sidecar was `lumen serve` on a free port with no token. Why: any local user or a DNS-rebinding page could reach it, and picking a free port races. Scenario: a shared CI runner. Change: R5, `lumen verify --stdio` over pipes; no port at all.
2. Issue: the parser grammar and per-key types were undefined. Why: CRLF, BOM, comments and backslashes in Windows paths would parse by accident. Scenario: `data_dir = "C:\\lumen"  # here`. Change: R1 grammar and type table; T1 cases.
3. Issue: precedence between `lumen.toml` and `.env` was stated two ways. Why: both end up as process variables. Scenario: a profile in both. Change: one ordered list, each source fills only unset variables, sources recorded in one map; a conflict test.
4. Issue: no timeouts and vague restart rules. Why: a cold load can take a minute on a loaded laptop. Scenario: `check()` hangs forever. Change: `timeout`, `SidecarTimeout`, restart allowance reset after success, the one-model-per-process note.
5. Issue: `SHA256SUMS.txt` comes from the same release as the archive, and `latest` is unpinned. Why: a replaced release replaces both. Scenario: a compromised release. Change: `version` required, optional pinned `sha256`, a corrupted-archive test through `LUMEN_RELEASE_BASE`.
6. Issue: untestable parts (R10 "exists", doctor memory floor, the Action test skipping the download). Change: the R10 rule, a 1 GiB memory threshold, the install script tested against a `file://` release.

The review stops at pass 2: pass 2's findings are changes to this text, not open questions.
