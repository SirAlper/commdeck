# ADR-0002: Bind the C++ libraries with ferrobridge through small facades

**Date**: 2026-12-08
**Status**: accepted (2026-12-08)
**Deciders**: Alper (project owner)

## Context

CommDeck needs a serial port library (v0.1) and an MQTT client (v0.2). Its main purpose is to try ferrobridge 0.3 from crates.io on real C++ libraries, and the PRD's priority rule says: a library that does not bind is first pushed with annotations and a small facade, the result is recorded in numbers, and only then do we fall back to a pure Rust crate. Milestone 0 measured both candidates (`docs/plans/m0-measurement.md`); the rule from the plan was to bind a library if its minimum use is reachable from safe Rust with annotations and a small facade.

| | wjwwood/serial (`serial.h`, 71 items) | Paho MQTT C++ v1.6.0 (4 headers, 207 items) |
|---|---|---|
| Reachable from safe Rust, no configuration | 13 (18%) | 57 (28%) |
| With annotations | 45 (63%), 1 annotation line | 65 (31%) after following the tool's advice; no promise possible on `mqtt::client` (it keeps a callback reference) |
| Minimum use without a facade | open, configure; **not** read, write, list | **none** of connect, subscribe, publish, receive |
| Facade | 8 items, 51 lines of C++, 2 annotation lines | 12 items, 94 lines of C++, 2 annotation lines |
| Minimum use with the facade | all five, tested over a `socat` pty pair | all four, tested against `mosquitto` |
| Build | sources compiled from `build.rs`; links `IOKit` + `CoreFoundation` on macOS | CMake, static, without SSL: 3 s, no warnings |

The blockers are ferrobridge 0.3 limits recorded as findings (FB-001 `size_t`, FB-006 fields of non-value classes, FB-008 annotations cannot target one overload, FB-017/FB-020 classes by value, `shared_ptr`, `std::chrono`), not defects of the libraries. Both facades are thin: they change types, not behavior.

## Decision

Both libraries are bound with ferrobridge 0.3, each through a small C++ facade that covers only what ferrobridge cannot bind: **wjwwood/serial** becomes the default backend of `commdeck-serial` (M2), **Paho MQTT C++** the default backend of `commdeck-mqtt` (M6, v0.2). The pure Rust crates (`serialport`, `rumqttc`) are kept as alternative backends behind a feature, behind the same driver API and the same conformance tests, so falling back is a one-crate change.

The rules for the binding crates:
1. Generated code lives only in the binding crates, in a private `mod generated`, and is committed (regenerated and checked by CI, a later ADR). Their public API exposes CommDeck types only: no `cxx`, `Pin`, `ffi::` or `ferrobridge::Error`.
2. The facade (`cpp/` of the binding crate) contains only what ferrobridge cannot bind; every facade function names the finding it works around (`// FB-001`). No overloaded names, fixed-width integer types.
3. Every annotation cites the C++ source it relies on (`file:line`), as in `measure/*/ferrobridge.toml`.
4. The facade size (items, lines of C++) and the annotation lines are tracked per ferrobridge release: shrinking the facade is the measurable goal handed to ferrobridge.
5. C++ objects are created, used and dropped on one thread per endpoint (architecture §2); CommDeck never writes `unsafe impl Send` (FB-011).

## Alternatives considered

### Alternative 1: pure Rust for both (`serialport`, `rumqttc`)
- **Pros**: no C++ toolchain, no CMake, no `IOKit` linking, easier `cargo install` and crates.io packaging; well-maintained crates.
- **Cons**: ends the ferrobridge trial after M0, while the PRD puts it first; findings that only show up when a binding is used for months (threading, crashes, regeneration, CI) would never be collected.
- **Why not chosen**: the minimum use of both libraries is reachable with small facades, so the priority rule says bind.

### Alternative 2: bind serial, fall back to `rumqttc` for MQTT
- **Pros**: no CMake build for v0.2; Paho is the harder library (classes by value, `shared_ptr`, member templates, callbacks).
- **Cons**: drops the library that taught the most about ferrobridge's limits on class-heavy APIs; the Paho facade already works.
- **Why not chosen**: the measurement does not justify it. It stays the first fallback if Paho's build or crash behaviour proves impractical in M6 (see Risks).

### Alternative 3: bind the raw APIs without facades
- **Pros**: no hand-written C++; the purest test of ferrobridge.
- **Cons**: reading, writing, listing ports and all of MQTT are unreachable from safe Rust.
- **Why not chosen**: the tool would not work. The facade is the measured cost, not a failure.

### Alternative 4: wait for ferrobridge to fix the blockers (`size_t`, per-overload annotations, classes by value)
- **Pros**: smaller facades, no workaround code.
- **Cons**: blocks CommDeck on another project's schedule.
- **Why not chosen**: the working rule is "do not wait: work around it on 0.3 and log it". The findings go to ferrobridge as issues (M8); when a release removes a blocker, the facade shrinks.

## Consequences

### Positive
- The ferrobridge trial continues with real use, and every later friction is recorded against a working baseline.
- Two backends behind one driver API give differential testing for free: the same conformance tests run on the ferrobridge binding and on the pure Rust crate.
- The facade size is a concrete, comparable number for ferrobridge's next milestone.

### Negative
- A C++17 compiler is needed to build CommDeck (not libclang: bindings are committed). On macOS the serial crate links `IOKit` and `CoreFoundation` by hand (FB-014).
- v0.2 adds a CMake build of Paho (or a system package), which makes `cargo install commdeck` and crates.io packaging harder (an open question of the PRD).
- About 150 lines of C++ facade to maintain, plus two backends per endpoint type.
- Generated names stay C++-style and change when annotations change (FB-009); only the binding crates see them.

### Risks
- **wjwwood/serial is unmaintained** (last commit 2022; `IOMasterPort` is deprecated since macOS 12). If a future SDK breaks it, or the conformance tests fail on macOS or Linux, `serialport` becomes the default; the finding is logged either way.
- **A crash in C++ ends the process.** Mitigation: timeouts on every blocking call, one thread per endpoint; an out-of-process driver host if it happens in practice.
- **Paho in M6**: if the CMake build, static linking on Linux CI or the package size makes v0.2 impractical, switch the default to `rumqttc` with a superseding ADR.
- **Upstream preconditions**: `write(const std::vector<uint8_t>&)` takes `&data[0]` of an empty vector (`serial.cc:266`) and `readline` uses `alloca(size)` (`serial.cc:181`). The facade never reaches either; this must stay so when it changes.
