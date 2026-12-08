#!/usr/bin/env bash
# Builds the Linux release archive: dist/commdeck-<version>-linux-<arch>.tar.gz with the binary, a
# .desktop file, the docs and the licenses, and its SHA-256 next to it. Default features only (the
# ferrobridge serial backend). Needs eframe's build packages (see CI) and cargo-about (notices).
set -euo pipefail
cd "$(dirname "$0")/.."

[[ "$(uname -s)" == Linux ]] || { echo "error: run this on Linux" >&2; exit 1; }
pkgid="$(cargo pkgid -p commdeck)"
version="${pkgid##*[#@]}"
arch="$(uname -m)"

cargo build --release --locked -p commdeck

name="commdeck-$version-linux-$arch"
stage="dist/$name"
rm -rf "$stage"
mkdir -p "$stage"
install -m 755 target/release/commdeck "$stage/commdeck"
install -m 644 packaging/commdeck.desktop LICENSE-MIT LICENSE-APACHE README.md CHANGELOG.md "$stage/"
scripts/notices.sh "$stage/THIRD_PARTY_NOTICES"

archive="dist/$name.tar.gz"
tar -C dist -czf "$archive" "$name"
(cd dist && sha256sum "$name.tar.gz" > "$name.tar.gz.sha256")
tar -tzf "$archive"
echo "$archive"
