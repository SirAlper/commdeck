#!/usr/bin/env bash
# Regenerates the committed ferrobridge bridge of commdeck-mqtt (ADR-0003): the facade
# cpp/mqtt_session.h over Eclipse Paho MQTT C++, with the annotations in ferrobridge.toml, into
# crates/commdeck-mqtt/src/generated/. CI runs it and fails if the result differs from the commit.
# Needs ferrobridge-cli 0.3.0 (the minor version of the `ferrobridge` runtime crate) and libclang.
set -euo pipefail
cd "$(dirname "$0")/.."

expected="ferrobridge 0.3."
actual="$(ferrobridge --version)"
if [[ "$actual" != "$expected"* ]]; then
  echo "error: need ferrobridge-cli 0.3.x (the runtime crate's minor version), found: $actual" >&2
  exit 1
fi
if [[ -z "${LIBCLANG_PATH:-}" ]] && command -v brew > /dev/null; then
  export LIBCLANG_PATH="$(brew --prefix llvm)/lib"   # Apple's libclang is found first otherwise
fi

crate=crates/commdeck-mqtt
ferrobridge generate "$crate/cpp/mqtt_session.h" \
  --include-as mqtt_session.h \
  --config "$crate/ferrobridge.toml" \
  --out-dir "$crate/src/generated" \
  -- -std=c++17 -I "$crate/cpp"
