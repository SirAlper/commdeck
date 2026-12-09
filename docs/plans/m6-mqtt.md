# Plan: Milestone 6 — MQTT client (v0.2), with the MQTT ↔ serial bridge (T7.3)

**Source PRD**: `docs/prd/commdeck.prd.md`
**Selected Milestone**: M6 — The user can connect to a broker, subscribe and publish; the MQTT ↔ serial bridge.
**Complexity**: Large
**Status**: in progress. Approved by the owner on 2026-12-09 (all remaining milestone plans approved together).

## Summary
A new binding crate, `commdeck-mqtt`, binds Eclipse Paho MQTT C++ through the 12-item `Session` facade measured in M0 (ADR-0002). Paho C and C++ are vendored as one submodule and compiled with `cc` from `build.rs`: no CMake, no system package. The bridge is committed (ADR-0003). `MqttDriver` runs a session on its endpoint thread like the serial driver (ADR-0001: Paho's async callbacks are not reachable, so it is a synchronous client polled by the endpoint thread). The app gets an "MQTT" module, and bridges get a second kind: serial ↔ MQTT topics.

## Patterns to Mirror
| Category | Source | Pattern |
|---|---|---|
| Binding crate | `crates/commdeck-serial` | Facade in `cpp/`, annotations in `ferrobridge.toml` citing `file:line`, `src/generated/` committed, `scripts/regen-*.sh`, `unsafe_code = "deny"` with the bridge in a private module |
| Driver | `commdeck_serial::SerialDriver` | `Driver` created on its thread; errors mapped to `EndpointErrorKind` |
| Facade | `measure/mqtt/mqtt_session.{h,cc}` | The measured `Session`; moved into the crate |
| External tools in tests | `crates/commdeck-serial/tests/support` | `socat` found on `PATH` with a clear message; the same for `mosquitto` |
| Views and bridges | `net_tool.rs`, `bridges.rs`, `profile.rs` | Form → spec with inline errors, Start/Stop, status line; TOML profile |

## Files to Change
| File | Action | Why |
|---|---|---|
| `crates/commdeck-mqtt/` (`Cargo.toml`, `build.rs`, `cpp/`, `ferrobridge.toml`, `src/`, `vendor/paho.mqtt.cpp`) | CREATE | The binding crate; Paho C++ v1.6.0 with Paho C v1.3.16 (its submodule) |
| `scripts/regen-mqtt.sh` | CREATE | Regenerates the committed bridge; CI checks it |
| `crates/commdeck-core/src/{frame,driver}.rs` | UPDATE | `Frame.mqtt` (topic, QoS, retain); `Control::{Subscribe, Unsubscribe}` |
| `crates/commdeck-core/src/profile.rs` | UPDATE | A bridge is serial ↔ TCP or serial ↔ MQTT; version 1 files still load |
| `crates/commdeck/src/mqtt.rs`, `bridges.rs`, `app.rs` | CREATE / UPDATE | The MQTT module; the bridge kind |
| `crates/commdeck/tests/mqtt.rs` | CREATE | End to end against a local `mosquitto` |
| `.github/workflows/*.yml` | UPDATE | Recursive submodules, `mosquitto`, the second regen check |
| `packaging/notices-vendored.txt`, `scripts/notices.sh` | UPDATE | Paho under EDL-1.0 (ADR-0005) |
| `docs/adr/0007-mqtt-in-frames-and-bridges.md` | CREATE | Proposed: MQTT metadata in `Frame`, the profile change |

## Tasks

### T6.1 — `commdeck-mqtt`
- **Action**: build Paho C (the `MQTTAsync` sources without SSL, `PAHO_MQTT_STATIC`, `VersionInfo.h` written to `OUT_DIR`) and Paho C++ with `cc`; the facade and shim with `ferrobridge-build`. Wrap the bridge in a safe `Session` API and `MqttDriver` (`MqttSpec`: broker, client id, optional user/password, keep-alive, clean session, subscriptions, an optional default publish topic; `send` publishes to the frame's topic or the default one; `Control::Subscribe`/`Unsubscribe`). Log every ferrobridge friction.
- **Validate**: against `mosquitto` on a free port: connect, subscribe, publish, receive (payload, topic, QoS, retain); unsubscribe stops delivery; a closed port gives a connect error; the broker stopping ends the endpoint with an error.

### T6.2 — The MQTT module
- **Action**: broker form (host, port, client id, user, password; TLS later), Connect/Disconnect, subscription list (filter, QoS, add/remove), publish box (topic, QoS, retain, text or hex), message view (time, topic, QoS, retained flag, payload as text or hex) with a topic filter.
- **Validate**: `egui_kittest` for the form; end to end: a message published from the app reaches `mosquitto_sub`, and one from `mosquitto_pub` shows in the view.

### T7.3 — MQTT ↔ serial bridge
- **Action**: `spawn_bridge` with `SerialDriver` and `MqttDriver`: messages on the subscribed topic go to the device; device data is published to the publish topic, one message per line (the driver splits on `\n` when asked). Profiles store the bridge kind. The Bridges module offers both kinds.
- **Validate**: `socat` pty + `mosquitto`: `mosquitto_pub` reaches the pty, a line written to the pty reaches `mosquitto_sub`; profile round trip with both kinds; a v0.1 profile still loads.

## Validation
```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features   # needs socat and mosquitto
scripts/regen-mqtt.sh && git diff --exit-code
cargo deny check
```

## Risks
| Risk | Likelihood | Mitigation |
|---|---|---|
| Paho does not build with `cc` alone (generated headers, platform flags) | Medium | Write `VersionInfo.h` from `build.rs`; flags from Paho's CMake files; ADR-0002's fallback is `rumqttc` |
| The facade needs more than M0's 12 items | Medium | Grow the facade, log what ferrobridge could not bind |
| `mosquitto` is not on `PATH` (Homebrew puts it in `sbin`) | High | The test helper also looks in `$(brew --prefix)/sbin` and honours `MOSQUITTO` |
| Paho C's threads outlive a session and leak between tests | Low | Each test checks `live_endpoint_threads()`; the facade disconnects in its destructor |

## Acceptance
- [x] All tasks complete
- [x] Validation passes
- [x] Patterns mirrored, not reinvented

## Results (2026-12-09)

**Binding** (`commdeck-mqtt`):
- Paho MQTT C++ v1.6.0 with Paho C v1.3.16, one submodule (Paho C nested in it), built with `cc` from `build.rs`: no CMake, no system package. `VersionInfo.h` is written to `OUT_DIR`; `PAHO_MQTT_STATIC`; `_GNU_SOURCE` and `pthread` on Linux; no SSL.
- `ferrobridge generate` bound the M0 facade whole: 2 classes, 12 functions and methods, nothing skipped. Two small facade changes: `connect` takes a connect timeout, and `Received::qos`, `Received::retained` and `Session::is_connected` are `noexcept`, so they bind without `Result`.
- One new friction: **FB-023** 🟡, `ferrobridge-build` compiles every source as C++, so Paho C needs its own `cc::Build` (draft 20 in `ferrobridge-issues-v0.1.md`). What worked without friction: `noexcept` methods lose their `Result` (those returning `std::string` keep it, for UTF-8); the owning wrapper forwards `&mut self` methods, so no `pin_mut()` is needed.
- Safe API: `Session` (connect with `ConnectOptions`, subscribe, unsubscribe, publish, `try_receive`, disconnect) and `MqttError` with an `ErrorKind` (connect, connection lost, invalid argument, rejected, backend), read from Paho's messages. The password is hidden from `Debug`.
- `MqttDriver` on the endpoint runtime (ADR-0001): received messages become `Rx` frames with MQTT metadata; `send` publishes to the frame's topic or the default one, one message per line when asked; `Control::Subscribe`/`Unsubscribe`; a lost connection closes the endpoint.
- The `rumqttc` fallback of ADR-0002 was not needed and is not written.

**Core**: `Frame.mqtt: Option<MqttMeta>` and `Qos`; `Control::Subscribe`/`Unsubscribe` (so `Control` is no longer `Copy`); profiles `version = 2` with `mqtt` bridges, written with the lowest version that holds them; a bridge sends data to a side without peers (MQTT) whenever it is open. **ADR-0007 is *proposed*; the owner decides.**

**App**: an "MQTT" module (broker form, subscriptions added and removed while connected, publish box with QoS and retain, message view with a topic filter) and a second bridge kind in "Bridges" (broker, topics, QoS, one message per line). Credentials are typed in the MQTT module and never saved.

**Tests**: `commdeck-mqtt` 9 unit tests and 8 against a `mosquitto` each test starts on a free port (pub/sub/unsubscribe, retained, invalid arguments, no broker, a lost connection, the driver with controls and a broker that stops, lines to the default topic, an open failure); they are skipped when `mosquitto` is missing. Core: profile v1/v2 and bridge tests. App: module tests, 3 end-to-end tests with `mosquitto_pub`/`mosquitto_sub`, and the serial ↔ MQTT bridge over a `socat` pty pair (its own test binary, so its thread count is exact). `cargo test --workspace --all-features` passes, as do clippy (default, all features, `serialport` only), `cargo doc -D warnings`, `cargo deny check` and both regen checks.

**CI**: submodules are checked out recursively; `mosquitto` is installed on Linux and macOS; the regen job also runs `scripts/regen-mqtt.sh`. Paho's Linux build is checked by CI only (built locally on macOS).

**Notices**: Paho C and C++ under EDL-1.0 in `packaging/notices-vendored.txt`, with their `edl-v10` and `NOTICE` files copied by `scripts/notices.sh`.
