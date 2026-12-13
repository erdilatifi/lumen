#!/usr/bin/env bash
set -euo pipefail

dest="${1:?usage: install.sh DEST}"
version="${LUMEN_VERSION:-}"
if [ -z "$version" ] || [ "$version" = "latest" ]; then
  echo "version must be a release tag such as v0.10.0; latest is not accepted" >&2
  exit 2
fi
base="${LUMEN_RELEASE_BASE:-https://github.com/erdilatifi/lumen/releases/download/$version}"

case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) target=x86_64-unknown-linux-gnu ext=tar.gz exe=lumen ;;
  Darwin-arm64) target=aarch64-apple-darwin ext=tar.gz exe=lumen ;;
  MINGW*-x86_64 | MSYS*-x86_64 | CYGWIN*-x86_64) target=x86_64-pc-windows-msvc ext=zip exe=lumen.exe ;;
  *) echo "no lumen release for $(uname -s) $(uname -m)" >&2; exit 2 ;;
esac
package="lumen-$version-$target"
archive="$package.$ext"

fetch() {
  case "$base" in
    file://*) cp "${base#file://}/$1" "$2" ;;
    *) curl -fsSL --retry 3 -o "$2" "$base/$1" ;;
  esac
}

digest() {
  if command -v sha256sum > /dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1
}

mkdir -p "$dest"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
fetch "$archive" "$work/$archive"
fetch SHA256SUMS.txt "$work/SHA256SUMS.txt"

actual="$(digest "$work/$archive")"
listed="$(awk -v name="$archive" '{ sub(/^\*/, "", $2) } $2 == name { print $1 }' "$work/SHA256SUMS.txt")"
if [ -z "$listed" ]; then
  echo "$archive is not listed in SHA256SUMS.txt" >&2
  exit 1
fi
if [ "$actual" != "$listed" ]; then
  echo "$archive does not match SHA256SUMS.txt: got $actual, listed $listed" >&2
  exit 1
fi
if [ -n "${LUMEN_SHA256:-}" ] && [ "$actual" != "$LUMEN_SHA256" ]; then
  echo "$archive does not match the pinned sha256: got $actual, pinned $LUMEN_SHA256" >&2
  exit 1
fi

extract_zip() {
  if command -v unzip >/dev/null 2>&1; then
    unzip -q -o "$1" -d "$2"
  elif command -v powershell.exe >/dev/null 2>&1 && command -v cygpath >/dev/null 2>&1; then
    powershell.exe -NoProfile -NonInteractive -Command "Expand-Archive -Force -LiteralPath '$(cygpath -w "$1")' -DestinationPath '$(cygpath -w "$2")'"
  elif command -v python3 >/dev/null 2>&1; then
    python3 -m zipfile -e "$1" "$2"
  else
    echo "no unzip, powershell.exe or python3 found to extract $1" >&2
    exit 1
  fi
}

case "$ext" in
  zip) extract_zip "$work/$archive" "$dest" ;;
  *) tar -xzf "$work/$archive" -C "$dest" ;;
esac
bin="$dest/$package/$exe"
chmod +x "$bin"
if [ -n "${GITHUB_OUTPUT:-}" ]; then
  echo "bin=$bin" >> "$GITHUB_OUTPUT"
fi
echo "$bin"
