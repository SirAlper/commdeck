#!/usr/bin/env bash
# M0 measurement of Eclipse Paho MQTT C++ (T0.6): counts the public items of four headers, generates
# the bridge raw, after following the tool's advice (9 more headers, `buffer_ref<char>` instantiated),
# and over the CommDeck facade (measure/mqtt/mqtt_session.h). Output goes to a temporary directory.
# Needs ferrobridge-cli 0.3.0, Homebrew LLVM and a checkout of paho.mqtt.cpp v1.6.0 with its submodule:
#   git clone --branch v1.6.0 --recurse-submodules https://github.com/eclipse-paho/paho.mqtt.cpp
#   PAHO_SRC=<that checkout> measure/mqtt/measure.sh
set -euo pipefail
cd "$(dirname "$0")/../.."
repo=$PWD
export LIBCLANG_PATH="${LIBCLANG_PATH:-$(brew --prefix llvm)/lib}"
paho="${PAHO_SRC:?set PAHO_SRC to a paho.mqtt.cpp v1.6.0 checkout}"
out="${1:-$(mktemp -d)}"
flags=(-I "$paho/include" -I "$paho/externals/paho.mqtt.c/src")

measured=(client message connect_options topic)
advised=(callback create_options properties server_response ssl_options string_collection
         subscribe_options token will_options)

total=0
for h in "${measured[@]}"; do
  python3 -I measure/count_items.py "$paho/include/mqtt/$h.h" "${flags[@]}" \
    -isysroot "$(xcrun --show-sdk-path)" -resource-dir "$("$(brew --prefix llvm)/bin/clang" -print-resource-dir)" \
    > "$out/count-$h.tsv"
  n=$(tail -1 "$out/count-$h.tsv" | cut -f2)
  echo "$h.h: $n items"
  total=$((total + n))
done
echo "TOTAL $total"

bridge() {
  local run=$1; shift
  local args=()
  for h in "$@"; do args+=("$paho/include/mqtt/$h.h" --include-as "mqtt/$h.h"); done
  ferrobridge generate --out-dir "$out/$run" "${args[@]}" "${extra[@]+"${extra[@]}"}" -- "${flags[@]}" \
    > "$out/$run.log" 2>&1
  echo "$run: $(grep '^✓' "$out/$run.log")"
}
extra=(); bridge raw "${measured[@]}"
printf '[templates]\nstring_ref = "mqtt::buffer_ref<char>"\n' > "$out/advice.toml"
extra=(--config "$out/advice.toml"); bridge advised "${measured[@]}" "${advised[@]}"

ferrobridge generate --out-dir "$out/facade" measure/mqtt/mqtt_session.h --include-as mqtt_session.h \
  --config measure/mqtt/ferrobridge.toml -- -I measure/mqtt > "$out/facade.log" 2>&1
echo "facade: $(grep '^✓' "$out/facade.log")"
echo "output: $out"
