# Plan: Milestone 7 — Serial ↔ TCP bridges and profiles

**Source PRD**: `docs/prd/commdeck.prd.md`
**Selected Milestone**: M7 — The user can save a bridge that exposes a device on the network and set it up again with one click (the MQTT ↔ serial bridge, T7.3, comes with M6 in v0.2).
**Complexity**: Large
**Status**: complete for v0.1 (2026-12-09; T7.3 comes with M6). Approved by the owner on 2026-12-09 (all remaining milestone plans approved together).

## Summary
A bridge joins two endpoints on its own thread (ADR-0001: "one per bridge"). It forwards what one receives to the other and counts the bytes. The first bridge kind is serial ↔ TCP server, like `ser2net`: every TCP client sees the device, and what any client sends goes to the device. Bridges are saved in a profile, a versioned TOML file. ADR-0004 (proposed) sets the profile schema, the policy for unknown fields and versions, and a safe default bind address (`127.0.0.1`). The "Bridges" module creates, starts, stops, saves and opens them.

## Patterns to Mirror
| Category | Source | Pattern |
|---|---|---|
| Endpoints | `crates/commdeck-core/src/runtime.rs` | `spawn::<D>(spec, waker)`, `EndpointHandle` closes and joins on drop |
| Drivers | `commdeck_core::net::TcpServerDriver`, `commdeck_serial::SerialDriver` | Reused as they are; peers in `Frame.peer` |
| Views | `crates/commdeck/src/net_tool.rs` | Form → spec with inline errors; Start/Stop; status line |
| Tests | `crates/commdeck/tests/terminal.rs` | `socat` pty pair, deadlines; `MockDriver` for core tests |

## Files to Change
| File | Action | Why |
|---|---|---|
| `crates/commdeck-core/src/bridge.rs` | CREATE | `spawn_bridge::<A, B>(a, b, waker) -> BridgeHandle`, `BridgeStats` |
| `crates/commdeck-core/src/profile.rs` | CREATE | `Profile { version, bridges }`, TOML load/save, version and unknown-field policy |
| `crates/commdeck/src/bridges.rs`, `app.rs` | CREATE / UPDATE | The Bridges module |
| `crates/commdeck/tests/bridge.rs` | CREATE | `socat` pty ↔ TCP client, both directions, client reconnect |
| `docs/adr/0004-profiles-and-safe-bind-address.md` | CREATE | Proposed, for the owner |
| `Cargo.toml`, `deny.toml` | UPDATE | `serde` 1.0.229 (derive), `toml` 1.2.3 (both MIT OR Apache-2.0) |

## Tasks

### T7.1 — Profiles
- **Action**: `Profile { version: u32, bridges: Vec<BridgeProfile> }`; `BridgeProfile { name, serial: SerialSettings, tcp: TcpSettings }` with plain data (path, baud, data bits 5–8, parity/stop bits/flow control as names, optional backend name; bind address). `Profile::from_toml` / `to_toml`. Version 1. A missing or newer version is refused with a clear message. Unknown fields are refused, so a typo is not ignored silently. The default bind is `127.0.0.1:<port>`.
- **Validate**: a round trip; a hand-written v1 file loads; unknown field → error naming it; version 2 → "newer CommDeck"; no version → error; defaults (bind on loopback).

### T7.2 — Serial ↔ TCP bridge
- **Action**: `spawn_bridge::<A, B>` starts both endpoints, then waits on both event channels and a stop channel with `select!`. A's `Rx` goes to B without a peer, so every client gets it; B's `Rx` goes to A. Bytes are counted each way, along with B's peers and bound address and A's and B's open state, plus the last errors. If either endpoint closes, the bridge stops. A client leaving does not close the serial port. `BridgeHandle::stop` and `Drop` join the bridge thread, and through it both endpoint threads.
- **Validate**: in core, `MockDriver` ↔ TCP server: scripted reads reach a TCP client, and client bytes reach the mock. End to end over a `socat` pty pair: device → client and client → device; the client disconnects, the serial port stays open, a second client works; stop frees the port; no thread is left.

### T7.4 — The Bridges module
- **Action**: a list of bridges from the current profile, each with a name, serial settings (the M3 form), a bind address with a warning when it is not loopback, Start/Stop, and counters (bytes each way, clients). "New bridge", "Remove", "Open profile…", "Save profile…" (`rfd`). A bridge is started from its profile entry.
- **Validate**: profile ↔ module state conversion tests (saving and opening brings back the same bridges); `egui_kittest`: the non-loopback warning appears; Start is disabled for an invalid entry.

## Validation
```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
cargo deny check
```

## Risks
| Risk | Likelihood | Mitigation |
|---|---|---|
| Exposing a device to the whole network by accident | Medium | Default bind `127.0.0.1`; a visible warning for any other address (ADR-0004) |
| A slow client stalls the device side | Low | The server writes with a 2 s timeout per client (M5); the bridge never blocks on one side for long |
| Profile format churn | Medium | A version field from day one; unknown fields refused; newer versions refused with a message |

## Acceptance
- [x] T7.1: profile tests pass; ADR-0004 written (proposed)
- [x] T7.2: bridge tests pass in core and end to end over `socat`
- [x] T7.4: module tests pass
- [x] CI green; docs updated

## Results (2026-12-09)

**Core** (`commdeck-core`):
- `bridge::spawn_bridge::<A, B>(a, b, names, waker) -> BridgeHandle`.
  - One bridge thread waits with `select!` on both event channels and a stop channel.
  - Bytes are counted from the `Tx` events, so only bytes that really went out are counted.
  - Device data that arrives while no client is connected is counted as discarded, not reported as an error.
  - The last 5 errors are kept, each prefixed with the side it came from.
  - If either side closes, the bridge stops.
  - `stop()` and `Drop` join the bridge thread, and through it both endpoint threads.
- `profile`: `Profile { version, bridges }` in TOML.
  - A file without a version, an older version (0) and a newer version are each refused with a message.
  - Unknown fields are refused, and the error names the field.
  - Data bits and baud rate are checked.
  - New bridges bind to `127.0.0.1:7000` by default.
- `MockSpec.gate` holds scripted reads until a test opens it.
- **ADR-0004 is *proposed*; the owner decides.**
- New workspace dependencies: `serde` 1.0.229 and `toml` 1.2.3, both MIT OR Apache-2.0. `cargo deny` passes.

**App**: the "Bridges" module (`bridges.rs`). Every module is now enabled.
- Each bridge has a name, the serial form, a TCP bind address, Start/Stop/Remove and a status line with counters and errors.
- A bind address that is not loopback shows a warning that the device can be reached from the network with no password or encryption.
- "New bridge", "Open profile…" and "Save profile…" (`rfd`).
- A bridge that stops by itself (for example the device was unplugged) is joined on the next frame, and its last counters stay visible.

**Tests**:
- Core: 4 bridge tests (`MockDriver` ↔ TCP server: both directions with counters; discards when no client is connected; a side closing; the error ring) and 6 profile tests.
- App:
  - module state ↔ profile round trips, in memory and through a file;
  - invalid entries cannot be saved;
  - `egui_kittest`: the warning appears for `0.0.0.0`, and Start is disabled for an invalid entry.
- End to end (`crates/commdeck/tests/bridge.rs`, `socat` pty pair):
  - device → client and client → device;
  - the first client leaves and the serial port stays open; a second client works;
  - the counters match;
  - after Stop no endpoint thread is left and the port can be bound again.

**Not in v0.1**: T7.3 (the MQTT ↔ serial bridge) is built with M6. The bridge core is generic over drivers, so an MQTT driver plugs into it.

**ferrobridge**: the bound `serial::Serial` now runs under a bridge too. It is created and dropped on its endpoint thread, which the bridge thread starts. No issue was found, and there is nothing new to log.
