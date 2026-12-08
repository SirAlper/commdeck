#!/usr/bin/env bash
# M0 measurement of wjwwood/serial (T0.1–T0.3): counts the public items of serial.h and generates
# the bridge without and with measure/serial/ferrobridge.toml. Output goes to a temporary directory;
# nothing here is committed. Needs ferrobridge-cli 0.3.0 and Homebrew LLVM.
set -euo pipefail
cd "$(dirname "$0")/../.."
export LIBCLANG_PATH="${LIBCLANG_PATH:-$(brew --prefix llvm)/lib}"
out="${1:-$(mktemp -d)}"
header=vendor/serial/include/serial/serial.h
flags=(-I vendor/serial/include)

python3 -I measure/count_items.py "$header" "${flags[@]}" \
  -isysroot "$(xcrun --show-sdk-path)" -resource-dir "$("$(brew --prefix llvm)/bin/clang" -print-resource-dir)" \
  > "$out/count.tsv"
tail -1 "$out/count.tsv"

for run in raw annotated; do
  config=()
  [[ $run == annotated ]] && config=(--config measure/serial/ferrobridge.toml)
  ferrobridge generate "$header" --out-dir "$out/$run" --include-as serial/serial.h \
    "${config[@]+"${config[@]}"}" -- "${flags[@]}" > "$out/$run.log" 2>&1
  echo "$run: $(grep '^✓' "$out/$run.log")"
done
echo "output: $out"
