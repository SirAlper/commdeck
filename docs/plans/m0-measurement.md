# Plan: Milestone 0 — Measurement (no UI)

**Source PRD**: `docs/prd/commdeck.prd.md`
**Selected Milestone**: M0 — Measurement: the ferrobridge coverage of the serial and MQTT libraries is known in numbers; a bind-or-fall-back decision is made for each.
**Complexity**: Medium
**Status**: in progress (draft plan, waiting for approval). T0.1 and T0.2 are done, T0.3 is started (2026-12-08). This file becomes the M0 report: when M0 ends, the sections Summary, Method, Numbers and Decision are filled in, as in ferrobridge's own M8 report.

## Summary
Bind two C++ communication libraries with ferrobridge 0.3 from crates.io, the way an outside user would, and measure how much of each is reachable from safe Rust: without configuration, with annotations, and with a small C++ facade. Every point of friction goes to `docs/ferrobridge-feedback.md`. M0 ends with ADR-0002: for each library, bind it with ferrobridge or fall back to a pure Rust crate (`serialport`, `rumqttc`). The priority rule of the PRD applies: annotations and a facade are tried, and counted, before any fallback.

No application or UI code is written in M0. The only code is measurement scripts (`measure/`), a facade header if T0.5 needs it, and a throwaway crate for the build test (T0.4).

## Patterns to Mirror
| Category | Source | Pattern |
|---|---|---|
| Report shape | ferrobridge's M8 report (`m8-px4-measurement.md` in its repository) (Summary, Method, Numbers per library, Cumulative scenarios, Findings) | Numbers before opinions; every claim has a command or a `file:line`; no third-party code copied into the repo |
| Denominator | `measure/count_items.py:1-12` (the M8 definition) | Public functions, constructors, methods, operators, fields, enums and constants, each once by USR; no destructors, deleted, private or implicit members |
| Measurement driver | `measure/serial/measure.sh` | One script per library: count, then `generate` raw and annotated into a temporary directory; nothing generated is committed in M0 |
| Annotations | `measure/serial/ferrobridge.toml:1-21` | Every promise cites the C++ source it is based on (`vendor/serial/src/...:line`); unannotatable promises are written as comments with their FB id |
| Friction log | `docs/ferrobridge-feedback.md` | One row per friction, `FB-NNN`, severity, workaround; mirrored in Turkish in the owner's notes with the same ids |
| Errors / logging / tests | — | No application code exists yet; none to mirror. M1 sets them up (architecture §6, §7) |

## Files to Change
| File | Action | Why |
|---|---|---|
| `docs/plans/m0-measurement.md` | CREATE → UPDATE | This plan, then the M0 report |
| `measure/count_items.py`, `measure/serial/measure.sh`, `measure/serial/ferrobridge.toml` | CREATE (done) → UPDATE | Serial measurement (T0.1–T0.3); `list_ports` annotations if any (T0.3) |
| `measure/serial/serial_ext.h`, `serial_ext.cc` | CREATE (only if T0.5 runs) | The facade; it moves to `crates/commdeck-serial/cpp/` in M2 if serial is bound |
| `measure/mqtt/measure.sh`, `measure/mqtt/ferrobridge.toml` | CREATE | Paho measurement (T0.6) |
| `docs/ferrobridge-feedback.md` | UPDATE | Every friction, immediately |
| `docs/adr/0002-c++-bindings-or-rust-crates.md`, `docs/adr/README.md`, `docs/adr/template.md` | CREATE | The decision (T0.7) |
| `docs/prd/commdeck.prd.md` | UPDATE | M0 row: `in-progress` now, `complete` at the end |

The throwaway build crate of T0.4 lives outside the repo (session scratchpad); only its numbers, errors and the exact `build.rs` lines go into this report.

## Tasks

### T0.1 — Raw generation on `serial.h` · done 2026-12-08
- **Action**: `ferrobridge parse`, `generate`, `suggest` on `vendor/serial/include/serial/serial.h` (`-I vendor/serial/include`), vendor/serial at `69e0372`.
- **Result**: bound "6 classes, 4 enums, 38 functions/methods; skipped 28". Every unbound item and its reason is in the table under *Numbers* below. `suggest` asks for 3 annotations, all about `Serial`'s `pimpl_`.
- **Validate**: `measure/serial/measure.sh` prints the same summary lines.

### T0.2 — Denominator · done 2026-12-08
- **Action**: count with `measure/count_items.py` (M8 rules); cross-check by hand.
- **Result**: 71 items (4 enums, 49 methods, 9 constructors, 8 fields, 1 function). The hand count agrees.
- **Validate**: `measure/serial/measure.sh` → `TOTAL 71`.

### T0.3 — Annotations from the source · started 2026-12-08
- **Done**: `[classes."serial::Serial"] keeps_references = false`, based on `serial.cc` and `impl/unix.cc` (citations in `measure/serial/ferrobridge.toml`). It makes `Serial` constructible: 49/71 bound, 45/71 reachable.
- **Found**: the `slice` annotations for `read`/`write` cannot be written (FB-008); both would stay unbound anyway (`size_t` return, FB-001).
- **Left**: read `list_ports_osx.cc` and `list_ports_linux.cc` (what `list_ports` returns, whether anything is kept or global); decide whether `PortInfo` needs anything beyond the facade. Fill the "with annotations" column for every item.
- **Validate**: every active annotation line has a `file:line`; `generate --config` has no warning about the annotation file.

### T0.4 — Build and link test
- **Action**: a scratch crate with `ferrobridge = "0.3"`, `cxx`, `ferrobridge-build = "0.3"` from crates.io; the annotated bridge committed into it (`Build::committed`); `build.rs` compiles `src/serial.cc`, `src/impl/unix.cc` and `list_ports_osx.cc` (Linux: `list_ports_linux.cc`) with C++17. On macOS link `IOKit` and `CoreFoundation` (`list_ports_osx.cc:6-9`; upstream CMake links `Foundation` and `IOKit`, `CMakeLists.txt:8-9,52`). Test: open one end of a `socat` pty pair with `Serial::new`, configure it, check `Err` for a missing port. Bytes cannot round-trip yet without T0.5.
- **Record**: compiler warnings from the vendored code, whether `ferrobridge-build` has a way to link a framework (prediction 9), time to the first linking test, every README gap.
- **Validate**: `cargo test` in the scratch crate: a test opens the pty and a test gets `Err` containing "IO Exception" for `/dev/does-not-exist` — or the blocker is in the log.

### T0.5 — Facade (needed: read, write and port listing are unbound)
- **Action**: `serial_ext.h/.cc`, namespace `commdeck_serial`, free functions taking `serial::Serial&`, fixed-width types, **no overloaded names** (FB-008):
  - `uint32_t read_into(serial::Serial&, uint8_t* buf, uint32_t len)` + `buf = { slice = "len" }`;
  - `uint32_t write_bytes(serial::Serial&, const uint8_t* data, uint32_t len)` + `data = { slice = "len" }`; an empty slice returns 0 without calling C++ (`serial.cc:266` takes `&data[0]` of the vector, so the vector overload must not be reached with an empty vector);
  - `uint32_t bytes_available(serial::Serial&)`;
  - `std::vector<std::string> list_port_names()`, `list_port_descriptions()`, `list_port_hardware_ids()`;
  - no `readline` wrapper: `readline`/`readlines` put `size` bytes on the stack with `alloca` (`serial.cc:181`, `:218`), so CommDeck frames lines in Rust (architecture §2, framers).
- **Measure**: raw / annotated / facade coverage; facade function count and C++ line count; whether the free functions take `Pin<&mut ffi::Serial>` instead of the wrapper (prediction 8).
- **Validate**: in the T0.4 crate, text and binary data written to pty A are read from pty B.

### T0.6 — Paho MQTT C++
- **Installability (checked 2026-12-08)**: Homebrew has only the C library (`libpaho-mqtt` 1.3.16, built with CMake and SSL, depends on `openssl@4`). `paho.mqtt.cpp` v1.6.0 (latest tag) needs CMake ≥ 3.13 (CMake 4.5.1 is installed), C++17, and either an installed Paho C ≥ 1.3.14 (`find_package(eclipse-paho-mqtt-c 1.3.14)`) or `PAHO_WITH_MQTT_C=ON` to build the C library from its submodule. SSL is on by default outside Windows. Ubuntu's `libpaho-mqttpp-dev`: not checked.
- **Action**: clone `paho.mqtt.cpp` v1.6.0 with its submodule outside the repo. The coverage numbers need only the headers (C++ + `MQTTAsync.h`); build it (`PAHO_WITH_MQTT_C=ON`, `PAHO_WITH_SSL=OFF`, static, into `~/opt/paho`) only for a link test, and time it. One bridge over `mqtt/client.h`, `message.h`, `connect_options.h`, `topic.h`; count, annotate, and if needed sketch the `Session` facade from architecture §8.
- **Validate**: for connect, subscribe, publish, receive: reachable from safe Rust or not, in numbers; with a local `mosquitto -p 18830` if a link test is done.

### T0.7 — Decision
- **Action**: ADR-0002 (`docs/adr/0002-c++-bindings-or-rust-crates.md`), with the rule from the planning notes: bind a library if its minimum use (serial: open, configure, read, write, list; MQTT: connect, subscribe, publish, receive) is reachable with annotations and a small facade; otherwise use `serialport` / `rumqttc`. Fill the report sections, the summary numbers in the feedback log, and the PRD's open questions it answers.
- **Validate**: ADR accepted by the owner; PRD M0 row `complete`.

## Numbers so far (serial, 2026-12-08)
ferrobridge-cli 0.3.0 (`cargo install --locked`, 24 s), Homebrew libclang 23.1.6, macOS 26.7.1 arm64, Rust 1.100.0. Apple's libclang (clang 21) gives the same bridge.

| | Bound | Reachable from safe Rust |
|---|---|---|
| No configuration | 46 / 71 (65%) | 13 / 71 (18%): enums, `Timeout` (a value type), `list_ports` (returns a cxx vector of unreadable `PortInfo`) |
| + 1 annotation line (`keeps_references = false`) | 49 / 71 (69%) | 45 / 71 (63%): `Serial` becomes constructible |
| Without the exception classes (60 items) | 49 / 60 | 45 / 60 (75%) |
| Minimum use (open, configure, read, write, list) | — | open and configure only → T0.5 |

| Unbound (annotated run) | Items | Reason | FB |
|---|---|---|---|
| `available`, `waitByteTimes`, `read` ×4, `readline` ×2, `readlines`, `write` ×3 | 12 | `size_t` in the signature (also a raw pointer, mutable `std::string&`/`std::vector&`, `std::string` by value: only the first reason is printed) | FB-001, FB-003, FB-008 |
| Exception constructors and `what()` (3 classes) | 7 | `const char*`, `std::string` by value, `char*` return | FB-007 |
| `PortInfo::port`, `description`, `hardware_id` | 3 | fields of a class that is not a value type | FB-006 |

Without configuration, 3 more are unbound (the `Serial` constructor, `setPort`, `setTimeout(Timeout&)`: "C++ has a place to keep the reference"), and the 29 bound `Serial` methods cannot be reached because no `Serial` can be created (FB-005).

## Validation
```bash
export LIBCLANG_PATH="$(brew --prefix llvm)/lib"
ferrobridge --version                     # 0.3.0
measure/serial/measure.sh                 # TOTAL 71; raw 38 functions/methods, 28 skipped; annotated 41, 25
measure/mqtt/measure.sh                   # T0.6
```

## Risks
| Risk | Likelihood | Mitigation |
|---|---|---|
| wjwwood/serial does not compile with the current macOS SDK or clang (unmaintained since 2022 on `main`) | Medium | A finding; record the errors; `serialport` remains the fallback |
| pty pairs reject some termios settings (custom baud) | Medium | Standard baud rates in tests; a known limit |
| `ferrobridge-build` cannot link macOS frameworks | Medium | `println!("cargo:rustc-link-lib=framework=IOKit")` in `build.rs`; log it (prediction 9) |
| Paho headers do not parse, or bind almost nothing | High | The numbers are the finding; `Session` facade; `rumqttc` |
| Paho build takes long or needs OpenSSL | Medium | Build without SSL; time it; headers alone are enough for the numbers |
| A ferrobridge fix is needed during M0 | Medium | Do not wait: work around it on 0.3 and log it |

## Acceptance
- [x] T0.1: every unbound item of `serial.h` with its reason
- [x] T0.2: "bound without annotations / total" in the report
- [ ] T0.3: "with annotations" column complete; every annotation cites `file:line`
- [ ] T0.4: a Rust test links against the vendored serial sources, or the blocker is recorded
- [ ] T0.5: raw / annotated / facade coverage and facade size compared; bytes round-trip on a pty pair
- [ ] T0.6: Paho numbers for connect, subscribe, publish, receive
- [ ] T0.7: ADR-0002 accepted; every friction in `docs/ferrobridge-feedback.md`
