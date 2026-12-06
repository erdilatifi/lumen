# Phase 12: release engineering

Source: `docs/strategy/roadmap.md` §6 Phase 12, goal "everything is ready to publish when the owner flips the switch". Pass 2, revised after the review at the end of this file.

## Problem

`release.yml` already builds three archives on a tag, but nothing can be rehearsed without publishing: a manual run needs an existing tag and ends in a GitHub release. CI runs on Linux only, so a macOS or Windows break is found by users. The `lumen-verify` wheel is pure Python and finds `lumen` on `PATH`, so `pip install` alone gives no verifier. There is no image on a registry, no PyPI path, no one-line install and no measured time to a first verified answer (T7).

## Requirements

R1. CI on three operating systems. A `cross-os` job builds `lumen-cli` and runs `cargo test --workspace` on `ubuntu-latest`, `macos-latest` and `windows-latest`. The Linux `rust` job keeps the Qdrant service and the contract checks; Qdrant tests already skip without `QDRANT_URL`.

R2. Python 3.11 floor for shipped Python. `lumen-verify` requires `>=3.11`, ruff targets `py311`, mypy checks `python_version = "3.11"`, and CI runs its tests on 3.11 and 3.13. The lab (`python/`) is a development tool, never published, and stays on 3.13.

R3. Supply chain. `cargo deny check` (existing job) and `cargo audit` both run in CI. `cargo audit` fails on a vulnerability; unmaintained crates stay warnings, as `deny.toml` already records them.

R4. Model licence table. `docs/book/src/models.md` lists every entry of `lumen_models::registry::SPECS`: id, Hugging Face repository, pinned revision, upstream model, licence, and training-data notes that limit use. A test fails when a registry entry or its revision is missing from the table.

R5. Platform wheels with the ONNX runtime. The release builds one `lumen-verify` wheel per target with the release `lumen` binary (ONNX Runtime linked as in the archive, and any runtime library copied beside it) in `lumen_verify/bin/`. Tags: `py3-none-manylinux_2_39_x86_64` (built on Ubuntu 24.04, glibc 2.39, because the ONNX Runtime prebuilt needs glibc 2.38 symbols), `py3-none-macosx_14_0_arm64`, `py3-none-win_amd64`. A pure sdist is the fallback on other platforms (it uses `LUMEN_BIN` or `PATH`). Each wheel is installed into a fresh Python 3.11 environment and checks a sentence with the bundled binary and no `LUMEN_BIN`.

R6. Dry run. `workflow_dispatch` on `release.yml` builds every artifact from any ref without a tag and never publishes: archives, wheels, sdist, replay demo, SBOM, `SHA256SUMS.txt`, the image (built and smoke-tested, not pushed) and the T7 measurement. An `assemble` job fails unless every expected file is present, and uploads them as one `release-dist` artifact. The publishing jobs (GitHub release, PyPI, GHCR push) run only on a tag push or the release-please call.

R7. GHCR image. `image.yml` (callable and dispatchable) builds `deploy/Dockerfile` for `linux/amd64`, starts it and checks `/health`, then pushes `ghcr.io/<owner>/lumen:<version>` and `:latest` only when its `push` input is true, with OCI labels from `docker/metadata-action`. arm64 is left out: a QEMU Rust release build exceeds the runner time budget.

R8. PyPI trusted publishing. A `pypi` job in the `pypi` environment with `id-token: write` publishes the wheels and sdist with `pypa/gh-action-pypi-publish` and no token. The PyPI pending publisher (project `lumen-verify`, workflow `release.yml`, environment `pypi`) is an owner step, documented.

R9. Install scripts. `install.sh` (Linux, macOS) and `install.ps1` (Windows) pick the archive for the platform, download it and `SHA256SUMS.txt` from the release (`LUMEN_VERSION`, default the latest release), refuse a checksum mismatch, install into `LUMEN_INSTALL_DIR` (default `~/.lumen/bin`) and print the `PATH` line to add. `LUMEN_DOWNLOAD_BASE` replaces the GitHub URL so the scripts are tested against a local server. They never edit shell profiles or the registry.

R10. T7, clean-container time to first verified answer, by path. `benchmarks/t7/measure.sh PATH` starts a clock in a fresh container, `ubuntu:24.04` for path `install` and `python:3.11-slim` for path `wheel`, or from `docker run` of the image (path `image`), then installs, pulls `nli-deberta-v3-xsmall`, verifies `benchmarks/t7/answers.jsonl` and stops when the report has a `supported` sentence. It writes `{path, seconds, runner, verdicts}` JSON. The dry run runs the three paths on `ubuntu-latest` against the artifacts it just built and uploads `t7-*.json`. T7 passes when every path is under 300 s. The number is recorded in the ledger only after a run, labelled as measured on a GitHub runner.

## Design

- `release.yml`: a `meta` job sets `version`, `ref` and `publish`: the tag and `true` on a tag push or a release-please call; `dry-run-<short sha>`, `github.sha` and `false` on dispatch, which takes no inputs. Jobs: `web` → `binaries` (archive and wheel per target) and `sdist`; `image` (calls `image.yml`, `push` only when `publish` is true); `assemble` checks the files against `deploy/release/expected-files.txt`; `publish` and `pypi` run only when `publish` is true. `t7` runs on dispatch only and does not gate `assemble`.
- `release-please.yml` keeps calling `release.yml` and grants `packages: write` for the image push.
- Wheel tag: `sdk/python/hatch_build.py` sets `pure_python = False` and the tag from `LUMEN_WHEEL_PLATFORM` when the variable is set; without it the wheel stays pure, so local builds are unchanged.
- Workflow checks without actionlint: `python/tests/test_release_workflows.py` parses the YAML and asserts the R1, R6, R7 and R8 invariants (three OS, dispatch never publishes, image push off on dispatch, PyPI by OIDC with no token, the expected artifact list matches the targets).

## Tests

- T1 `lumen-models`: every `SPECS` id and revision is a row of `models.md` with a non-empty licence.
- T2 workflow invariants (above), in the Python job.
- T3 `install.sh` against a local HTTP server: installs, refuses a bad checksum, refuses an unknown platform. T4 the same for `install.ps1` where PowerShell exists. Both run in `cross-os`.
- T5 `lumen-verify` on 3.11 and 3.13; the bundled-binary path in the wheel smoke test.
- T6 the hatch hook: no variable gives a pure wheel; with it, the tag is set.

## Owner items

- Run the dry run (Actions → release → Run workflow) and attach its result; it is the acceptance check and records T7.
- Create the PyPI pending publisher for project `lumen-verify` and the `pypi` environment. PyPI checks the top-level workflow, so register two: `release-please.yml` (it calls `release.yml`, because a tag made with `GITHUB_TOKEN` starts no workflow) and `release.yml` (a tag pushed by hand). Superseded in M48: PyPI refused the attestation made inside the reusable `release.yml`, so uploads run from the top-level `pypi.yml`, which `release.yml` starts, and only `pypi.yml` needs a publisher. Make the GHCR package public after the first push.
- Push the `v0.1.0` tag (or merge the release-please PR) to publish.

## Review

Elephant (the whole) and Goldfish (a reader with no context), two passes.

Pass 1

1. Issue: the first draft let dispatch publish behind a `publish: true` input. Why: one mis-click publishes a release that cannot be withdrawn from PyPI. Scenario: a rehearsal run with the box ticked uploads 0.1.0 to PyPI before the tag exists. Change: dispatch never publishes; only a tag or release-please does (R6).
2. Issue: wheels tagged `manylinux_2_17` by habit. Why: the binary is built against the runner's glibc and would fail on older systems with a symbol error. Scenario: CentOS 8 pip picks the wheel and `lumen` dies at start. Change: build Linux on Ubuntu 24.04 and tag `manylinux_2_39` (R5); the ONNX Runtime prebuilt references glibc 2.38 symbols, so Ubuntu 22.04 cannot link it.
3. Issue: T7 measured on the laptop. Why: building the image runs a Rust release build inside Docker, which the machine limits forbid, and no published artifact exists for the other paths. Scenario: the build swaps and the timing is meaningless. Change: T7 runs in the dry run on a GitHub runner and is labelled as such (R10).

Pass 2

4. Issue: the Goldfish could not tell whether the lab package must meet the 3.11 floor. Why: "a Python 3.11 floor" reads as all Python. Scenario: a contributor lowers the lab to 3.11 and breaks 3.12+ syntax for no user gain. Change: R2 names the shipped package only and says why.
5. Issue: the `ms-marco-minilm-l6` licence is Apache-2.0 but it was trained on MS MARCO. Why: the dataset's non-commercial terms are owner item O1 already. Scenario: a reader takes Apache-2.0 as the whole story. Change: the table has a training-data column that says so.
