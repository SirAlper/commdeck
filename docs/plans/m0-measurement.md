# Plan: Milestone 0 — Measurement (no UI)

**Source PRD**: `docs/prd/commdeck.prd.md`
**Selected Milestone**: M0 — Measurement: the ferrobridge coverage of the serial and MQTT libraries is known in numbers; a bind-or-fall-back decision is made for each.
**Complexity**: Medium
**Status**: in progress. Plan approved by the owner on 2026-12-08. T0.1–T0.6 are done (serial and Paho); ADR-0002 is written and waits for the owner's acceptance. This file becomes the M0 report: when M0 ends, the sections Summary, Method, Numbers and Decision are filled in, as in ferrobridge's own M8 report.

## Summary
Bind two C++ communication libraries with ferrobridge 0.3 from crates.io, the way an outside user would, and measure how much of each is reachable from safe Rust: without configuration, with annotations, and with a small C++ facade. Every point of friction goes to `docs/ferrobridge-feedback.md`. M0 ends with ADR-0002: for each library, bind it with ferrobridge or fall back to a pure Rust crate (`serialport`, `rumqttc`). The priority rule of the PRD applies: annotations and a facade are tried, and counted, before any fallback.

**Result**: both libraries bind. Neither reaches its minimum use from safe Rust without help (serial: open and configure only, and only after one annotation; Paho: nothing), and both reach all of it with one or two annotation lines and a small C++ facade (serial: 8 items, 51 lines; Paho: 12 items, 94 lines), tested over a `socat` pty pair and against `mosquitto`. 20 frictions are logged (FB-001…FB-020; 3 🟠, 13 🟡, 4 🔵), none blocking. Decision: ADR-0002, bind both through facades and keep `serialport` / `rumqttc` as alternative backends.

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
| `measure/serial/serial_ext.h`, `serial_ext.cc` | CREATE (done) | The facade; it moves to `crates/commdeck-serial/cpp/` in M2 if serial is bound |
| `measure/mqtt/measure.sh`, `measure/mqtt/ferrobridge.toml`, `measure/mqtt/mqtt_session.h/.cc` | CREATE (done) | Paho measurement and the `Session` facade (T0.6) |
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

### T0.3 — Annotations from the source · done 2026-12-08
- **Result**: one annotation, `[classes."serial::Serial"] keeps_references = false`, based on `serial.cc` and `impl/unix.cc` (citations in `measure/serial/ferrobridge.toml`). It makes `Serial` constructible: 49/71 bound, 45/71 reachable.
- **Found**: the `slice` annotations for `read`/`write` cannot be written (FB-008); both would stay unbound anyway (`size_t` return, FB-001).
- **`list_ports`** needs no annotation: it takes nothing and returns `PortInfo` objects built and copied by value (`list_ports_osx.cc:210-284`, `list_ports_linux.cc:297-334`). Its fields are the problem (FB-006). On macOS only IOKit callout paths (`/dev/cu.*`) are listed (`list_ports_osx.cc:241`), so `socat` ptys never appear in it (matters for M4 T4.3).
- **Validate**: every active annotation line has a `file:line`; `generate --config` has no warning about the annotation file. ✓

### T0.4 — Build and link test · done 2026-12-08
- **Result**: a scratch crate (`cxx` 1.0.205, `ferrobridge` 0.3.0, `ferrobridge-build` 0.3.0 from crates.io) links against the vendored sources and passes its tests: a `socat` pty opens and is configured (baud rate, timeout, port name), a missing port is `Err("serial::Serial::Serial: IO Exception (2): No such file or directory, file …/unix.cc, line 151.")`, a read on a closed port is `Err` with `PortNotOpenedException`. 47 s from `cargo new` to the first green test (tool time), with one link error on the way.
- **Compiler warnings** from the vendored code under C++17 and Apple clang 21: one, `IOMasterPort` deprecated since macOS 12 (`list_ports_osx.cc:220`). The shim compiles without warnings.
- **Linking**: the first test binary failed with 15 undefined `IO*`/`CF*` symbols; `ferrobridge-build` has no way to link a framework (FB-014, prediction 9). The `build.rs` that works:
  ```rust
  let mut build = ferrobridge_build::Build::new();
  build.committed("src/ffi")
      .include_dir(format!("{serial}/include")).include_dir("src/ffi").include_dir(facade_dir)
      .file(format!("{serial}/src/serial.cc")).file(format!("{serial}/src/impl/unix.cc"))
      .file(format!("{facade_dir}/serial_ext.cc"));
  if cfg!(target_os = "macos") {
      build.file(format!("{serial}/src/impl/list_ports/list_ports_osx.cc"));
      println!("cargo:rustc-link-lib=framework=IOKit");          // FB-014
      println!("cargo:rustc-link-lib=framework=CoreFoundation");
  } else {
      build.file(format!("{serial}/src/impl/list_ports/list_ports_linux.cc"));
  }
  build.compile("serial")?;
  ```
- **Original plan**: a scratch crate with `ferrobridge = "0.3"`, `cxx`, `ferrobridge-build = "0.3"` from crates.io; the annotated bridge committed into it (`Build::committed`); `build.rs` compiles `src/serial.cc`, `src/impl/unix.cc` and `list_ports_osx.cc` (Linux: `list_ports_linux.cc`) with C++17. On macOS link `IOKit` and `CoreFoundation` (`list_ports_osx.cc:6-9`; upstream CMake links `Foundation` and `IOKit`, `CMakeLists.txt:8-9,52`). Test: open one end of a `socat` pty pair with `Serial::new`, configure it, check `Err` for a missing port. Bytes cannot round-trip yet without T0.5.
- **Record**: compiler warnings from the vendored code, whether `ferrobridge-build` has a way to link a framework (prediction 9), time to the first linking test, every README gap.
- **Validate**: `cargo test` in the scratch crate: a test opens the pty and a test gets `Err` containing "IO Exception" for `/dev/does-not-exist` — or the blocker is in the log.

### T0.5 — Facade · done 2026-12-08
- **Facade** (`measure/serial/serial_ext.h/.cc`, namespace `commdeck_serial`): fixed-width types, **no overloaded names** (FB-008), a second header of the same bridge:
  - `uint32_t read_into(serial::Serial&, uint8_t* buf, uint32_t len)` + `buf = { slice = "len" }`;
  - `uint32_t write_bytes(serial::Serial&, const uint8_t* data, uint32_t len)` + `data = { slice = "len" }`; an empty slice returns 0 without calling C++ (`serial.cc:266` takes `&data[0]` of a vector, undefined for an empty one);
  - `uint32_t bytes_available(serial::Serial&)`;
  - `class PortList` (a snapshot of `list_ports()`): `size()`, `port(i)`, `description(i)`, `hardware_id(i)`; an index out of range throws `std::out_of_range` with a readable message (libc++'s own `at()` says only "vector"). One snapshot instead of three `list_port_*()` vectors keeps the three columns consistent. ferrobridge does not count its private `std::vector<serial::PortInfo>` as a place to keep a reference, so it binds without annotations;
  - no `readline` wrapper: `readline`/`readlines` put `size` bytes on the stack with `alloca` (`serial.cc:181`, `:218`), so CommDeck frames lines in Rust (architecture §2, framers).
- **Size**: 8 items (3 functions, 5 members of `PortList`), 51 lines of C++ without blank and comment lines (21 header, 30 source), 2 annotation lines.
- **Result**: all 8 bound; the free functions take `Pin<&mut ffi::Serial>`, not the wrapper: `serial::read_into(port.pin_mut(), &mut buf)` (FB-015, prediction 8). A test writes text and all 256 byte values in both directions over a `socat` pty pair and reads them back; `bytes_available` sees pending bytes; the port list prints `/dev/cu.*` devices.
- **Also found**: one `ferrobridge.toml` cannot serve the bridge with and without the facade (FB-016); `measure.sh` cuts the file.

### T0.6 — Paho MQTT C++ · done 2026-12-08
- **Installability (checked 2026-12-08)**: Homebrew has only the C library (`libpaho-mqtt` 1.3.16, built with CMake and SSL, depends on `openssl@4`). `paho.mqtt.cpp` v1.6.0 (latest tag) needs CMake ≥ 3.13 (CMake 4.5.1 is installed), C++17, and either an installed Paho C ≥ 1.3.14 (`find_package(eclipse-paho-mqtt-c 1.3.14)`) or `PAHO_WITH_MQTT_C=ON` to build the C library from its submodule. SSL is on by default outside Windows. Ubuntu's `libpaho-mqttpp-dev`: not checked.
- **Source**: `paho.mqtt.cpp` v1.6.0 (`c0b43a4`, 2026-02-24) with `externals/paho.mqtt.c` at `4a939dd`, cloned outside the repo. Built for the link test with `-G Ninja -DPAHO_WITH_MQTT_C=ON -DPAHO_WITH_SSL=OFF -DPAHO_BUILD_STATIC=ON -DPAHO_BUILD_SHARED=OFF` into `~/opt/paho`: 3 s, no warnings. The coverage numbers need only the headers.
- **Denominator**: 207 items in the four headers of the plan (`client.h` 36, `message.h` 49, `connect_options.h` 100, `topic.h` 22). `measure/count_items.py` now also counts public `static const` members of classes (2 here; M8 excluded only type-trait helpers); the serial count is unchanged.
- **Raw** (one bridge over the four headers): 72 / 207 bound (35%); 57 reachable (28%): `mqtt::client` (8 bound methods) and `mqtt::topic` (7) have no owning wrapper, since none of their constructors bind (FB-005). Reasons for the 135 unbound items:

  | Reason | Items |
  |---|---|
  | `string_ref` = `buffer_ref<char>`, a class template not instantiated | 31 + 4 |
  | A type from a header not in the bridge (`properties.h`, `string_collection.h`, ...) | 22 + 9 |
  | Rvalue reference parameters | 13 |
  | `std` types: `shared_ptr` (`const_message_ptr`, `token_ptr`), `std::variant` (`persistence_type`), `std::function`, `std::chrono` | 20 |
  | Member function templates (`std::chrono` durations) | 10 |
  | A place to keep a reference (parameter or `this`) | 14 |
  | Assignment operators | 5 |
  | `const void*` payloads | 4 |
  | `static constexpr` members | 2 |
  | A class taken by value (`client::connect(connect_options)`) | 1 |

- **Following the tool's advice** (the 9 headers it names, `string_ref = "mqtt::buffer_ref<char>"` in `[templates]`): 80 / 207 bound (39%), 65 reachable (31%); the bridge has 13 headers, 344 skipped items and 108 annotation places. `string_ref` is taken by value everywhere, so instantiating it only uncovers the next reason (FB-017).
- **Minimum use, raw API**: connect, subscribe, publish, receive — **none** reachable. `client` cannot be constructed; `connect(connect_options)` takes a class by value; `publish` takes `string_ref` by value, a `shared_ptr` or `const void*`; `consume_message` returns a `shared_ptr`.
- **Annotations on the raw API: not written.** The one-line promise `[classes."mqtt::client"] keeps_references = false` would be false: `set_callback` keeps the callback's address (`src/client.cpp:72`, `userCallback_ = &cb`), so ferrobridge is right to ask. Per-parameter promises could at best make `client` constructible; receiving stays impossible (`shared_ptr`).
- **Facade** (`measure/mqtt/mqtt_session.h/.cc`, architecture §8): `Session` (constructor, `connect`, `disconnect`, `is_connected`, `subscribe`, `unsubscribe`, `publish`, `try_receive`) and `Received` (`topic`, `payload`, `qos`, `retained`): 12 items, 94 lines of C++ (43 header, 51 source), 2 annotation lines (`keeps_references = false` for `Session`, which holds `std::unique_ptr<mqtt::client>` to a forward-declared class, and `data = { slice = "len" }`), each promise citing Paho's source (`measure/mqtt/ferrobridge.toml`). All 12 bind; `try_receive` returns `Result<Option<Received>>`.
- **Link test** (scratch crate, crates.io `ferrobridge` 0.3.0, static `paho-mqttpp3` + `paho-mqtt3a` linked by hand after `compile()`, FB-014): against a local `mosquitto` 2.1.4 on a free port, two sessions connect, one subscribes to `commdeck/test/#`, the other publishes all 256 byte values with QoS 1; the message arrives with its topic, payload and QoS; a second `try_receive(100)` is `None`; unsubscribe and disconnect work. Connecting to a port with no broker is `Err("commdeck_mqtt::Session::connect: MQTT error [-1]: TCP/TLS connect failure")`. 15 s from `cargo new` to the first green test; it linked on the first try.

### T0.7 — Decision · ADR written 2026-12-08, waiting for acceptance
- **Action**: ADR-0002 (`docs/adr/0002-c++-bindings-or-rust-crates.md`), with the rule from the planning notes: bind a library if its minimum use (serial: open, configure, read, write, list; MQTT: connect, subscribe, publish, receive) is reachable with annotations and a small facade; otherwise use `serialport` / `rumqttc`. Fill the report sections, the summary numbers in the feedback log, and the PRD's open questions it answers.
- **Validate**: ADR accepted by the owner; PRD M0 row `complete`.

## Numbers so far (serial, 2026-12-08)
ferrobridge-cli 0.3.0 (`cargo install --locked`, 24 s), Homebrew libclang 23.1.6, macOS 26.7.1 arm64, Rust 1.100.0. Apple's libclang (clang 21) gives the same bridge.

| | Bound | Reachable from safe Rust |
|---|---|---|
| No configuration | 46 / 71 (65%) | 13 / 71 (18%): enums, `Timeout` (a value type), `list_ports` (returns a cxx vector of unreadable `PortInfo`) |
| + 1 annotation line (`keeps_references = false`) | 49 / 71 (69%) | 45 / 71 (63%): `Serial` becomes constructible |
| + facade (8 items, 51 lines of C++, 2 more annotation lines) | — | 51 / 71 (72%): `read(uint8_t*, size_t)`, `write(const uint8_t*, size_t)`, `available` and the three `PortInfo` fields through the facade |
| Without the exception classes (60 items) | 49 / 60 | 45 / 60 (75%) → with the facade 51 / 60 (85%) |
| Minimum use (open, configure, read, write, list) | — | annotated: open and configure only; **with the facade: all five**, tested on a `socat` pty pair |

Still unreachable with the facade: 9 `Serial` members, all convenience overloads that Rust rebuilds from `read_into`/`write_bytes` (`waitByteTimes`, `read` into a vector or string or returning a string, both `readline`, `readlines`, `write` of a vector or string), and the 11 items of the exception classes (C++ exceptions already reach Rust as `Err` with their `what()` text).

| Unbound (annotated run) | Items | Reason | FB |
|---|---|---|---|
| `available`, `waitByteTimes`, `read` ×4, `readline` ×2, `readlines`, `write` ×3 | 12 | `size_t` in the signature (also a raw pointer, mutable `std::string&`/`std::vector&`, `std::string` by value: only the first reason is printed) | FB-001, FB-003, FB-008 |
| Exception constructors and `what()` (3 classes) | 7 | `const char*`, `std::string` by value, `char*` return | FB-007 |
| `PortInfo::port`, `description`, `hardware_id` | 3 | fields of a class that is not a value type | FB-006 |

Without configuration, 3 more are unbound (the `Serial` constructor, `setPort`, `setTimeout(Timeout&)`: "C++ has a place to keep the reference"), and the 29 bound `Serial` methods cannot be reached because no `Serial` can be created (FB-005).

## Method
For each library, the same three runs: `ferrobridge generate` with no configuration, with annotations written only from the C++ source (each citing `file:line`), and with a facade header added to the same bridge. The denominator is counted independently of ferrobridge with libclang (`measure/count_items.py`, the M8 rules). "Reachable" means callable from safe Rust: a bound method of a class with no owning wrapper (FB-005) does not count. The minimum use of each library is then exercised in a throwaway crate that depends only on crates.io releases, against real endpoints (`socat` ptys, `mosquitto`). Times are tool time from `cargo new` to the first green test.

## Decision
[ADR-0002](../adr/0002-c++-bindings-or-rust-crates.md) (proposed): bind wjwwood/serial and Paho MQTT C++ with ferrobridge 0.3, each through a small C++ facade that only covers what ferrobridge cannot bind; `serialport` and `rumqttc` stay as alternative backends behind the same driver API and the same conformance tests. The facade size and the annotation lines are tracked per ferrobridge release.

| | Minimum use reachable: raw | annotated | with facade | Facade | Decision |
|---|---|---|---|---|---|
| wjwwood/serial | 0 / 5 (`Serial` cannot be constructed) | 2 / 5 (open, configure) | 5 / 5 | 8 items, 51 lines | bind (M2) |
| Paho MQTT C++ | 0 / 4 | 0 / 4 (no honest promise on `mqtt::client`) | 4 / 4 | 12 items, 94 lines | bind (M6, v0.2) |

## Validation
```bash
export LIBCLANG_PATH="$(brew --prefix llvm)/lib"
ferrobridge --version                     # 0.3.0
measure/serial/measure.sh                 # TOTAL 71; raw 38 functions/methods, 28 skipped; annotated 41, 25; facade 49, 25
PAHO_SRC=~/opt/src/paho.mqtt.cpp measure/mqtt/measure.sh   # TOTAL 207; raw 72, 136 skipped; advised 165, 344; facade 12, 0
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
- [x] T0.3: "with annotations" column complete; every annotation cites `file:line`
- [x] T0.4: a Rust test links against the vendored serial sources, or the blocker is recorded
- [x] T0.5: raw / annotated / facade coverage and facade size compared; bytes round-trip on a pty pair
- [x] T0.6: Paho numbers for connect, subscribe, publish, receive
- [ ] T0.7: ADR-0002 accepted; every friction in `docs/ferrobridge-feedback.md`
