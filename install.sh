#!/bin/sh
set -eu

repo="erdilatifi/lumen"
version="${LUMEN_VERSION:-latest}"
dir="${LUMEN_INSTALL_DIR:-$HOME/.lumen/bin}"
base="${LUMEN_DOWNLOAD_BASE:-}"

fail() {
    echo "lumen install: $*" >&2
    exit 1
}

fetch() {
    if command -v curl >/dev/null 2>&1; then
        curl -fsSL -o "$2" "$1"
    elif command -v wget >/dev/null 2>&1; then
        wget -qO "$2" "$1"
    else
        fail "curl or wget is required"
    fi
}

sha256() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1" | cut -d' ' -f1
    else
        shasum -a 256 "$1" | cut -d' ' -f1
    fi
}

case "$(uname -s)-$(uname -m)" in
    Linux-x86_64) target=x86_64-unknown-linux-gnu ;;
    Darwin-arm64) target=aarch64-apple-darwin ;;
    *) fail "no release archive for $(uname -s) $(uname -m); build from source instead" ;;
esac

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

if [ "$version" = latest ]; then
    [ -z "$base" ] || fail "set LUMEN_VERSION when LUMEN_DOWNLOAD_BASE is set"
    fetch "https://api.github.com/repos/$repo/releases/latest" "$tmp/latest.json"
    version=$(sed -n 's/.*"tag_name": *"\([^"]*\)".*/\1/p' "$tmp/latest.json" | head -n 1)
    [ -n "$version" ] || fail "could not find the latest release"
fi
base="${base:-https://github.com/$repo/releases/download/$version}"

package="lumen-$version-$target"
archive="$package.tar.gz"
fetch "$base/$archive" "$tmp/$archive"
fetch "$base/SHA256SUMS.txt" "$tmp/SHA256SUMS.txt"

expected=$(awk -v f="$archive" '$2 == f || $2 == "*" f { print $1 }' "$tmp/SHA256SUMS.txt")
[ -n "$expected" ] || fail "$archive is not listed in SHA256SUMS.txt"
[ "$expected" = "$(sha256 "$tmp/$archive")" ] || fail "checksum mismatch for $archive"

tar -xzf "$tmp/$archive" -C "$tmp"
mkdir -p "$dir"
cp -R "$tmp/$package/." "$dir/"

echo "lumen $version installed in $dir"
echo "Add it to PATH:  export PATH=\"$dir:\$PATH\""
