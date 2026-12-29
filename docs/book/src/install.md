# Installing and releases

Every release ships the same `lumen` binary three ways. Pick the one that fits. The first release is [`v0.1.0`](https://github.com/erdilatifi/lumen/releases/tag/v0.1.0). Its wheels are on PyPI as `lumen-verify` and on the release page.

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

A release whose notes say the Windows program is not signed has no publisher signature, so Windows will warn about an unknown publisher. Check the file against the release's checksum and build provenance ([Verifying a release](security.md#verifying-a-release)).

## Desktop app

The desktop app is Lumen in its own window, with no terminal and no browser. Its packages are built by the `desktop packages` workflow and are not part of a release yet. They are not signed.

- **Windows x86_64.** `Lumen_<version>_x64-setup.exe` installs for your user only, into `%LOCALAPPDATA%\Lumen`, and asks for no administrator. Windows SmartScreen warns about it because it is unsigned. Windows 10 and 11 normally have the WebView2 runtime already; the installer fetches it when it is missing, which needs the internet.
- **Debian and Ubuntu, x86_64.** `sudo apt install ./Lumen_<version>_amd64.deb` also installs the window library. It needs glibc 2.39 or newer, so Ubuntu 24.04 or Debian 13.
- **Other Linux, x86_64.** Make `Lumen_<version>_amd64.AppImage` executable and run it. It carries the window library and needs glibc 2.39 or newer and the graphics and font libraries a desktop system normally has, among them `libgles2`. Without FUSE, start it with `APPIMAGE_EXTRACT_AND_RUN=1`.

Your documents and settings are in `%LOCALAPPDATA%\app.lumen.desktop\data` on Windows and `~/.local/share/app.lumen.desktop/data` on Linux. Models are in `~/.cache/lumen/models`, which the command line program also uses.

A build that has an update key has an **Updates** menu. It asks before it installs, can skip a version or ask again in a day, and can update from a signed file on a computer without internet. A download that breaks continues where it stopped, and anything that fails leaves the installed version as it was. The Debian package is downloaded and checked, and you install it yourself. No published build has a key yet. Docker and PyPI installs do not update themselves: pin a version, and change the pin to upgrade or go back.

Removing the app keeps your data. On Windows the uninstaller has a box, "Delete the application data", that is empty unless you tick it; `uninstall.exe /S /DELETEAPPDATA` does the same without a window. It does not remove the models. On Linux, remove the folders above yourself if you do not want them.

## Python wheel

```sh
pip install lumen-verify
```

The wheel for Linux x86_64 and aarch64 (glibc 2.39 or newer), macOS arm64 and Windows x86_64 carries the `lumen` binary and its ONNX runtime, so `lumen_verify.check` works with nothing else installed. Python 3.9 or newer. There is no musl wheel. Before 0.2.0, the wheels were for x86_64 Linux, macOS arm64 and Windows only and needed Python 3.11.

From 0.2.0 the first `check()` downloads the verifier if it is missing, unless `LUMEN_OFFLINE=1` is set. `python -m lumen_verify` runs the bundled binary, for example `python -m lumen_verify pull nli-deberta-v3-xsmall` for an air-gapped machine. On other platforms pip takes the source distribution, which looks for `lumen` through `LUMEN_BIN` or `PATH`; so does `pip install ./sdk/python` from a checkout.

## Container image

```sh
docker run -p 127.0.0.1:7700:7700 -v lumen-data:/data -v lumen-models:/models ghcr.io/erdilatifi/lumen:latest
```

The image runs `lumen serve` as a non-root user, keeps your data in `/data` and models in `/models`. The port is published on loopback only; put a TLS proxy in front before you expose it. Tags are the release version and `latest`; images are linux/amd64. See [upgrading](upgrading.md).

## Models

Each path downloads models on first use with `lumen pull <id>`. Their licences are in [Models and licences](models.md).

## How a release is built

`.github/workflows/release.yml` builds every artifact: the archives for four platforms, a wheel per platform and the source distribution, the replay demo, a CycloneDX SBOM, `SHA256SUMS.txt` and the container image. It runs the binary, the wheel (on Python 3.9 and 3.13) and the image before anything is kept, and it fails when the file list differs from `deploy/release/expected-files.txt`.

- **Dry run.** Actions → release → Run workflow. It builds and checks everything for the current commit under the version `dry-run-<sha>` and never publishes: no GitHub release, no image push, no PyPI upload. It also measures time to the first verified answer from a clean container on each path (`benchmarks/t7/measure.sh`) and uploads the result as the `t7` artifact.
- **Release.** Merging the release-please pull request, or pushing a `v*` tag, runs the same jobs and then publishes: a GitHub release with build provenance, the image on GHCR, and the wheels and source distribution on PyPI through trusted publishing, with no stored token. The PyPI upload runs in its own top-level workflow, `pypi.yml`, which the release starts once the GitHub release exists: PyPI cannot verify an upload made inside a reusable workflow. To publish a release's files again by hand, run Actions → pypi with its tag.
- **Windows signing.** Signing is optional. With the repository secrets `WINDOWS_SIGN_PFX` (a PFX file as base64) and `WINDOWS_SIGN_PASSWORD` set, the release signs `lumen.exe` before it goes into the archive and the wheel, and checks the signature; a stable tag also needs a certificate that Windows trusts and a timestamp, and any failure stops the release. Without `WINDOWS_SIGN_PFX` the release is published unsigned, the build log warns and the release notes say so. The notes follow the `lumen.exe` inside the archive: if it carries no signature although a certificate is set, nothing is published and all jobs have to run again. A tag with a `-`, such as `v1.2.0-preview.1`, is published as a pre-release.
