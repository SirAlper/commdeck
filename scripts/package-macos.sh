#!/usr/bin/env bash
# Builds the macOS release archive: dist/CommDeck.app (ad-hoc signed, not notarized) zipped as
# dist/commdeck-<version>-macos-<arch>.zip, with its SHA-256 next to it. Default features only
# (the ferrobridge serial backend). Needs Xcode's command line tools and cargo-about (notices).
set -euo pipefail
cd "$(dirname "$0")/.."

[[ "$(uname -s)" == Darwin ]] || { echo "error: run this on macOS" >&2; exit 1; }
pkgid="$(cargo pkgid -p commdeck)"
version="${pkgid##*[#@]}"
arch="$(uname -m)"
# One minimum for the Rust code and the vendored C++ that cc compiles.
export MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-11.0}"

cargo build --release --locked -p commdeck

app=dist/CommDeck.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/release/commdeck "$app/Contents/MacOS/commdeck"
sed -e "s/@VERSION@/$version/g" -e "s/@MIN_MACOS@/$MACOSX_DEPLOYMENT_TARGET/g" \
  packaging/Info.plist.in > "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist" > /dev/null
cp LICENSE-MIT LICENSE-APACHE README.md CHANGELOG.md "$app/Contents/Resources/"
scripts/notices.sh "$app/Contents/Resources/THIRD_PARTY_NOTICES"

# Ad hoc: arm64 refuses unsigned code, and a bundle needs one signature over all of it. This is not a
# Developer ID signature; Gatekeeper still asks on first launch (README, "Install").
codesign --force --deep --sign - "$app"
codesign --verify --deep --strict "$app"

archive="dist/commdeck-$version-macos-$arch.zip"
rm -f "$archive"
ditto -c -k --keepParent "$app" "$archive"
(cd dist && shasum -a 256 "$(basename "$archive")" > "$(basename "$archive").sha256")
echo "$archive"
