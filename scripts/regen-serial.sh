#!/usr/bin/env bash
# Regenerates the committed ferrobridge bridge of commdeck-serial (ADR-0003): wjwwood/serial's
# serial.h plus the facade cpp/serial_ext.h, with the annotations in ferrobridge.toml, into
# crates/commdeck-serial/src/generated/. CI runs it and fails if the result differs from the commit.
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

crate=crates/commdeck-serial
ferrobridge generate \
  "$crate/vendor/serial/include/serial/serial.h" "$crate/cpp/serial_ext.h" \
  --include-as serial/serial.h --include-as serial_ext.h \
  --config "$crate/ferrobridge.toml" \
  --out-dir "$crate/src/generated" \
  -- -std=c++17 -I "$crate/vendor/serial/include" -I "$crate/cpp"
