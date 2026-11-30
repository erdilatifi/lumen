#!/usr/bin/env bash
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
. "$here/../lib/lexical.sh"

version=v0.0.0-example
case "$(uname -s)" in
  Linux) target=x86_64-unknown-linux-gnu exe=lumen ;;
  Darwin) target=aarch64-apple-darwin exe=lumen ;;
  *) target=x86_64-pc-windows-msvc exe=lumen.exe ;;
esac
package="lumen-$version-$target"
release="$work/release"
mkdir -p "$release/$package"
cp "$lumen" "$release/$package/$exe"
if [ "$exe" = lumen.exe ]; then
  (cd "$release" && python -m zipfile -c "$package.zip" "$package")
  archive="$package.zip"
else
  tar -czf "$release/$package.tar.gz" -C "$release" "$package"
  archive="$package.tar.gz"
fi
rm -rf "${release:?}/$package"
if command -v sha256sum > /dev/null; then sum=(sha256sum); else sum=(shasum -a 256); fi
(cd "$release" && "${sum[@]}" "$archive" > SHA256SUMS.txt)
good="$(cut -d' ' -f1 "$release/SHA256SUMS.txt")"
export LUMEN_VERSION="$version" LUMEN_RELEASE_BASE="file://$release"

bin="$(LUMEN_SHA256="$good" "$root/action/install.sh" "$work/installed" | tail -n 1)"
"$bin" --version

if LUMEN_SHA256="$(printf '0%.0s' $(seq 1 64))" "$root/action/install.sh" "$work/pinned" > /dev/null 2>&1; then
  echo "a wrong pinned sha256 was accepted" >&2
  exit 1
fi
printf 'tampered' >> "$release/$archive"
if "$root/action/install.sh" "$work/tampered" > /dev/null 2>&1; then
  echo "a corrupted archive was accepted" >&2
  exit 1
fi

export GITHUB_STEP_SUMMARY="$work/summary.md" GITHUB_OUTPUT="$work/output"
LUMEN_BIN="$bin" LUMEN_INPUT="$here/../cli-verify/answers.jsonl" LUMEN_FAIL_ON="contradicted>0" \
  LUMEN_REPORTS="$work/reports.jsonl" "$root/action/run.sh"
grep -q '^exit-code=0$' "$work/output"
grep -q '^| 1 | supported | 1 |' "$work/summary.md"
grep -q '^| 2 | unsupported | 0 |' "$work/summary.md"
echo "github-action: ok"
