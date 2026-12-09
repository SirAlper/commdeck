#!/usr/bin/env bash
# Writes THIRD_PARTY_NOTICES to the path given (ADR-0005). Part 1 is the hand-kept list in
# packaging/notices-vendored.txt followed by the license texts it names, read from their sources
# (the serial and Paho submodules, the epaint_default_fonts crate). Part 2 is cargo-about's listing of the
# Rust crates in the release (default features), using about.toml and about.hbs.
set -euo pipefail
out="${1:?usage: scripts/notices.sh <output file>}"
cd "$(dirname "$0")/.."

command -v cargo-about > /dev/null || {
  echo "error: needs cargo-about (cargo install cargo-about --locked --features cli)" >&2
  exit 1
}
fonts_dir="$(cargo metadata --format-version 1 --locked |
  python3 -I -c 'import json, os, sys
for p in json.load(sys.stdin)["packages"]:
    if p["name"] == "epaint_default_fonts":
        print(os.path.join(os.path.dirname(p["manifest_path"]), "fonts")); break')"
[[ -d "$fonts_dir" ]] || { echo "error: epaint_default_fonts not found" >&2; exit 1; }

section() {
  printf '\n\n=== %s ===\n\n' "$1"
  cat "$2"
}

tmp="$(mktemp)"
trap 'rm -f "$tmp"' EXIT
{
  cat packaging/notices-vendored.txt
  section "wjwwood/serial: LICENSE" crates/commdeck-serial/vendor/serial/LICENSE
  paho=crates/commdeck-mqtt/vendor/paho.mqtt.cpp
  section "Eclipse Paho MQTT C++: edl-v10" "$paho/edl-v10"
  section "Eclipse Paho MQTT C++: NOTICE" "$paho/NOTICE"
  section "Eclipse Paho MQTT C: edl-v10" "$paho/externals/paho.mqtt.c/edl-v10"
  section "Eclipse Paho MQTT C: NOTICE" "$paho/externals/paho.mqtt.c/NOTICE"
  for f in Hack-Regular.txt OFL.txt UFL.txt emoji-icon-font-mit-license.txt egui-icons.txt; do
    section "epaint_default_fonts: fonts/$f" "$fonts_dir/$f"
  done
  printf '\n\nPart 2: Rust crates\n-------------------\n\n'
  cargo about generate --locked --fail -m crates/commdeck/Cargo.toml about.hbs
} > "$tmp"
mv "$tmp" "$out"
trap - EXIT
