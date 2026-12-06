# Installing and releases

Every release ships the same `lumen` binary three ways. Pick the one that fits. The first release is [`v0.1.0`](https://github.com/erdilatifi/lumen/releases/tag/v0.1.0). Its wheels are on the release page; until `lumen-verify` is on PyPI (open item O3), install the wheel for your platform from there instead of `pip install lumen-verify`.

## Install script

Linux x86_64 and macOS on Apple silicon:

```sh
curl -fsSL https://raw.githubusercontent.com/erdilatifi/lumen/main/install.sh | sh
```

Windows x86_64, in PowerShell:

```powershell
irm https://raw.githubusercontent.com/erdilatifi/lumen/main/install.ps1 | iex
```

The script downloads the archive for your platform from the release, checks it against the release's `SHA256SUMS.txt`, refuses on a mismatch, and puts `lumen` in `~/.lumen/bin`. `LUMEN_VERSION` picks a tag instead of the latest release, `LUMEN_INSTALL_DIR` another folder. Other platforms build from source.

## Python wheel

```sh
pip install lumen-verify
```

The wheel for Linux x86_64 (glibc 2.39 or newer), macOS arm64 and Windows x86_64 carries the `lumen` binary and its ONNX runtime, so `lumen_verify.check` works with nothing else installed. Python 3.11 or newer. `python -m lumen_verify` runs the bundled binary, for example `python -m lumen_verify pull nli-deberta-v3-xsmall`. On other platforms pip takes the source distribution, which looks for `lumen` through `LUMEN_BIN` or `PATH`; so does `pip install ./sdk/python` from a checkout.

## Container image

```sh
docker run -p 127.0.0.1:7700:7700 -v lumen-models:/models ghcr.io/erdilatifi/lumen:latest
```

The image runs `lumen serve` as a non-root user and keeps models in `/models`. The port is published on loopback only; put a TLS proxy in front before you expose it. Tags are the release version and `latest`; images are linux/amd64.

## Models

Each path downloads models on first use with `lumen pull <id>`. Their licences are in [Models and licences](models.md).

## How a release is built

`.github/workflows/release.yml` builds every artifact: the archives for three platforms, a wheel per platform and the source distribution, the replay demo, a CycloneDX SBOM, `SHA256SUMS.txt` and the container image. It runs the binary, the wheel (on Python 3.11) and the image before anything is kept, and it fails when the file list differs from `deploy/release/expected-files.txt`.

- **Dry run.** Actions → release → Run workflow. It builds and checks everything for the current commit under the version `dry-run-<sha>` and never publishes: no GitHub release, no image push, no PyPI upload. It also measures time to the first verified answer from a clean container on each path (`benchmarks/t7/measure.sh`) and uploads the result as the `t7` artifact.
- **Release.** Merging the release-please pull request, or pushing a `v*` tag, runs the same jobs and then publishes: a GitHub release with build provenance, the image on GHCR, and the wheels and source distribution on PyPI through trusted publishing, with no stored token. The PyPI upload runs in its own top-level workflow, `pypi.yml`, which the release starts once the GitHub release exists: PyPI cannot verify an upload made inside a reusable workflow. To publish a release's files again by hand, run Actions → pypi with its tag.
