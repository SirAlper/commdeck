#!/usr/bin/env bash
# M0 measurement of wjwwood/serial (T0.1–T0.3): counts the public items of serial.h and generates
# the bridge without and with the annotations (crates/commdeck-serial/ferrobridge.toml), then with the
# facade (crates/commdeck-serial/cpp/serial_ext.h) as a second header of the same bridge. Output goes to a temporary directory;
# nothing here is committed. Needs ferrobridge-cli 0.3.0 and Homebrew LLVM.
set -euo pipefail
cd "$(dirname "$0")/../.."
export LIBCLANG_PATH="${LIBCLANG_PATH:-$(brew --prefix llvm)/lib}"
out="${1:-$(mktemp -d)}"
crate=crates/commdeck-serial
header=$crate/vendor/serial/include/serial/serial.h
flags=(-I $crate/vendor/serial/include)

python3 -I measure/count_items.py "$header" "${flags[@]}" \
  -isysroot "$(xcrun --show-sdk-path)" -resource-dir "$("$(brew --prefix llvm)/bin/clang" -print-resource-dir)" \
  > "$out/count.tsv"
tail -1 "$out/count.tsv"

generate() {
  local run=$1; shift
  ferrobridge generate --out-dir "$out/$run" "$@" > "$out/$run.log" 2>&1
  echo "$run: $(grep '^✓' "$out/$run.log")"
}
generate raw "$header" --include-as serial/serial.h -- "${flags[@]}"
# FB-016: annotations for items that are not in the bridge are errors, so the run without the facade
# uses the part of the file before the facade's annotations.
sed '/^# --- Facade/,$d' $crate/ferrobridge.toml > "$out/serial-only.toml"
generate annotated "$header" --include-as serial/serial.h \
  --config "$out/serial-only.toml" -- "${flags[@]}"
generate facade "$header" $crate/cpp/serial_ext.h --include-as serial/serial.h --include-as serial_ext.h \
  --config $crate/ferrobridge.toml -- "${flags[@]}" -I $crate/cpp
echo "output: $out"
