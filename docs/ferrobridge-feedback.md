# ferrobridge feedback log

CommDeck uses [ferrobridge](https://crates.io/crates/ferrobridge-cli) 0.3 from crates.io the way an outside user would. Every point of friction is recorded here as one row: a bug, a missing feature, a confusing message, a heavy annotation burden, a gap in the documentation. "I did not know this and searched the README for it" counts too.

**Flow:**
1. Add a row the moment you hit it (short), with the next free `FB-NNN` id. Code and annotations that exist because of a finding carry its id (`// FB-003`).
2. If it can be reproduced, open an issue in the ferrobridge repository and put the link in the "Issue" column, with the smallest header that shows it if possible (it becomes a ferrobridge fixture).
3. When the next ferrobridge milestone is planned, this table is read together with the other feedback.

**Severity:** 🔴 blocking (no workaround) · 🟠 workaround exists · 🟡 annoying · 🔵 documentation.

**Environment:** ferrobridge-cli 0.3.0 (`cargo install --locked`), macOS (arm64), Homebrew LLVM; exact versions are in the M0 report (`docs/plans/m0-measurement.md`).

| ID | Date | Library | What happened | Severity | Workaround | Issue |
|---|---|---|---|---|---|---|
| FB-001 | 2026-12-08 | serial | `size_t` in a signature blocks the whole I/O surface of `serial::Serial`: 12 of its 44 members (`available`, `waitByteTimes`, all 4 `read`, both `readline`, `readlines`, all 3 `write`). Nothing can be read or written from safe Rust. Proposal: map `size_t` to `usize` (cxx supports it) | 🟠 | A C++ facade with `uint32_t` (T0.5) | |
| FB-002 | 2026-12-08 | serial | The `size_t` message says "use a fixed-width type such as `std::int64_t`": a signed type for an unsigned one, and advice to change a header that a user of a third-party library cannot change. It should name the user's options (a facade) or say it is a known limit | 🔵 | — | |
| FB-003 | 2026-12-08 | serial | Only the first reason is reported per item. `read(uint8_t*, size_t)` is reported for its pointer, but its `size_t` return blocks it too; `readline(std::string&, size_t, std::string)` is reported only for `size`, not for the `std::string` taken by value or the mutable `std::string&`. Fixing one reason only reveals the next | 🟡 | Read the signature yourself | |
| FB-004 | 2026-12-08 | serial | For `read(uint8_t* buffer, size_t size)` and `write(const uint8_t* data, size_t size)`, `generate` says the pointer "must be annotated as `borrowed`" and that `suggest` prints a draft. `borrowed` means a single object, so following the advice would be a wrong promise for an array (the right answer is `{ slice = "size" }`); and `suggest` prints nothing for these parameters | 🟡 | Know the `slice` syntax from the README | |
| FB-005 | 2026-12-08 | serial | A class whose constructors are all unbound gets no owning wrapper, yet its methods count as bound: without configuration the summary says "38 functions/methods", 29 of them `Serial` methods that safe Rust cannot reach (and the exception classes' copy constructors, which need an `&ffi::X` that cannot be obtained). Nothing says the class cannot be created. Proposal: "`X` has no bound constructor: N methods are unreachable", and count them apart. Seen again on Paho: `mqtt::client` (8 bound methods) and `mqtt::topic` (7) have no owning wrapper; an `ℹ` line exists for classes with *no* public constructor, but not for classes whose public constructors all fail | 🟡 | Notice the missing `pub struct Serial` in `bridge.rs` | |
| FB-006 | 2026-12-08 | serial | `PortInfo` (three public `std::string` fields) is not a value type, so its fields are unreadable ("use accessor methods": the library has none). `list_ports()` returns `UniquePtr<CxxVector<ffi::PortInfo>>`, a cxx type in the safe API, with no data reachable. Proposal: getters for public fields of classes that are not value types, or a Rust struct with `String` fields | 🟠 | Facade: `list_port_*()` returning `std::vector<std::string>` (T0.5) | |
| FB-007 | 2026-12-08 | serial | The three exception classes (`std::exception` subclasses, 11 items) produce 10 warnings and bind only unusable items. A class cannot be left out: `[classes."X"]` accepts only `keeps_references`, `skip` exists only for functions. Proposal: `[classes."X"] skip = true`, or recognize exception classes (their `what()` already reaches `Err`) | 🟡 | Ignore the noise | |
| FB-008 | 2026-12-08 | serial | An annotation key applies to every overload with that name, and a parameter annotation that does not fit one overload is an **error** (the README describes a warning). `read` has 4 overloads and `write` 3, so `buffer = { slice = "size" }` / `data = { slice = "size" }` cannot be written at all; there is no key for one overload. Each error is also printed twice | 🟠 | Facade (no configuration workaround) | |
| FB-009 | 2026-12-08 | serial | Enabling one annotation renamed a function that was already bound: without configuration the `uint32_t` overload of `setTimeout` was the only one bound and was called `setTimeout`; once `keeps_references = false` also binds `setTimeout(Timeout&)`, it becomes `setTimeout_u32_u32_u32_u32_u32` (and the other `setTimeout_mut_Timeout`). Code using the bridge breaks on an annotation change, and there is no `rust_name` to pin a name. Names otherwise stay C++ camelCase (`isOpen`, `getPort`) | 🟡 | Hide the generated names behind CommDeck's own API | |
| FB-010 | 2026-12-08 | serial | Default arguments are not modelled: `Serial::new` takes all 7 arguments (C++ gives defaults for 6), `Timeout::new` all 5 | 🟡 | The driver passes every argument from `SerialSpec`; `Timeout` is a value type and can be built as a struct literal | |
| FB-011 | 2026-12-08 | serial | The owning wrapper `Serial` is `!Send` and there is no annotation to promise it (checked in the generated `bridge.rs`). A device handle that cannot move to an I/O thread forces a design around it | 🟡 | Construct and drop the C++ object on its own thread (architecture §2) | |
| FB-012 | 2026-12-08 | — | `ferrobridge generate … 2>&1 \| head` exits with 101: it panics writing warnings to the closed pipe (the files are written). `parse \| head` exits 0 | 🟡 | Do not pipe the output into `head` | |
| FB-013 | 2026-12-08 | — | Without `LIBCLANG_PATH`, `ferrobridge doctor` reports ✓ for Apple's libclang (clang 21), while the README says to use Homebrew LLVM on macOS. For `serial.h` both give the same bridge. `doctor` could say whether the loaded libclang can read the SDK's `<string>`/`<vector>` | 🔵 | Use Homebrew LLVM as the README says | |
| FB-014 | 2026-12-08 | serial | `ferrobridge-build` has no way to link a system library or framework: the vendored `list_ports_osx.cc` needs `IOKit` and `CoreFoundation`, and the first test binary failed to link with 15 undefined `IO*`/`CF*` symbols. The README's `build.rs` example does not mention linking. Proposal: `Build::link_lib`/`link_framework`, or a README line | 🟡 | `println!("cargo:rustc-link-lib=framework=IOKit")` (and `CoreFoundation`) in `build.rs` | |
| FB-015 | 2026-12-08 | serial | A facade has to be written as free functions taking `serial::Serial&` (methods cannot be added to a third-party class, and a subclass would need inheritance). These bind as `read_into(port: Pin<&mut ffi::Serial>, buf: &mut [u8])`, not on the owning wrapper: every call is `serial::read_into(port.pin_mut(), &mut buf)`, and `Pin` and `ffi::Serial` appear in the safe API. Proposal: take `&mut Serial` (the wrapper) in the safe layer, or bind free functions whose first parameter is `T&` as methods of `T` | 🟡 | Call `pin_mut()`; CommDeck's driver hides it | |
| FB-016 | 2026-12-08 | serial | One `ferrobridge.toml` cannot serve two bridges: an annotation for an item that is not in the bridge is an error, so the file with the facade's annotations fails on a bridge of `serial.h` alone. The message says "`commdeck_serial::read_into` was not found in the header. Write the full C++ name", although the name is full: the header is simply not in this bridge. `--config` takes one file. This hurts measuring (raw vs. facade) and libraries with platform-specific headers. Proposal: a warning when the name's namespace or header is absent, or several `--config` files | 🟡 | Cut the file per bridge (`measure/serial/measure.sh`) | |
| FB-017 | 2026-12-08 | Paho | Following `generate`'s advice leads to a dead end. On `client.h`, `message.h`, `connect_options.h`, `topic.h` it asks to add 9 more headers and to instantiate `mqtt::buffer_ref<char>` in `[templates]`; doing so grows the bridge from 4 to 13 headers, the skipped items from 136 to 344 and the annotation places from 18 to 108, while the four headers go only from 72 to 80 bound items of 207 and connect, subscribe, publish and receive all stay unreachable. With the template instantiated, all 32 uses of `string_ref` fail on the next reason: it is taken by value. Proposal: check the other reasons before advising ("even instantiated, `string_ref` is taken by value") | 🟡 | Read the signatures; write a facade | |
| FB-018 | 2026-12-08 | Paho | Messages name the library's alias as "a standard library type": "`persistence_type`: This standard library type is not supported yet" (it is `std::variant<no_persistence, string, iclient_persistence*>`), likewise `const_message_ptr` (`std::shared_ptr`) and `update_connection_handler` (`std::function`). The user has to look up which `std` type is meant | 🔵 | Look up the alias | |
| FB-019 | 2026-12-08 | Paho | `static constexpr` members of a class (`message::DFLT_QOS`, `DFLT_RETAINED`) are "Global and static variables are not supported yet", while the README says `const`/`constexpr` number constants become `pub const`; this holds only at namespace scope, and the README does not say so | 🟡 | Repeat the value in Rust | |
| FB-020 | 2026-12-08 | Paho | The README's "Known limits" leave out the reasons that block most of Paho: classes taken by value (32 items after following the advice), rvalue references (13), `std::shared_ptr`/`std::variant`/`std::function`/`std::chrono` (21), member function templates with `std::chrono` (10). A user reads the limits only from the warnings | 🔵 | — | |
| FB-021 | 2026-12-09 | serial | `Build::committed(dir)` does not put `dir` on the include path, so cxx's generated `bridge.rs.cc` fails with "'shim.h' file not found" until `include_dir(dir)` is added as well. The doc comment speaks only of the roots of `--include-as`/`--shim-include`, not of the committed directory itself. Met in M0 T0.4 and again in M2 | 🟡 | `.include_dir("src/generated")` next to `.committed("src/generated")` (`crates/commdeck-serial/build.rs`) | |
| FB-022 | 2026-12-09 | serial | `ferrobridge::Error::Cpp` carries the C++ item and `what()`, not the exception's class. wjwwood/serial throws `IOException`, `PortNotOpenedException` and `SerialException`; Rust can tell them (and errno) apart only by parsing the text. CommDeck needs "port not found" vs. other I/O errors | 🟡 | Match the text wjwwood formats for `ENOENT` (`"IO Exception (2):"`, `crates/commdeck-serial/src/backend/fb.rs`) | |

## v0.1 filing summary (M8, T8.3)
Every finding is either to be filed, with a draft in [`ferrobridge-issues-v0.1.md`](ferrobridge-issues-v0.1.md), or not filed, with the reason. Every draft that has a header was run with ferrobridge-cli 0.3.0 on 2026-12-09 and shows its finding; the others (build, runtime and README findings) describe the setup (FB-004's `suggest` part and FB-008's double printing appear only on the full wjwwood/serial header; the drafts say so). None is 🔴; 19 drafts cover 21 findings. The owner files them and puts each link in the "Issue" column above; until then the column stays empty.

| ID | Decision | Draft | Note |
|---|---|---|---|
| FB-001 | to file (owner) | [1](ferrobridge-issues-v0.1.md) | One issue with FB-002 |
| FB-002 | to file (owner) | [1](ferrobridge-issues-v0.1.md) | One issue with FB-001 |
| FB-003 | to file (owner) | [8](ferrobridge-issues-v0.1.md) | One issue with FB-017 |
| FB-004 | to file (owner) | [9](ferrobridge-issues-v0.1.md) |  |
| FB-005 | to file (owner) | [7](ferrobridge-issues-v0.1.md) |  |
| FB-006 | to file (owner) | [3](ferrobridge-issues-v0.1.md) |  |
| FB-007 | to file (owner) | [13](ferrobridge-issues-v0.1.md) |  |
| FB-008 | to file (owner) | [2](ferrobridge-issues-v0.1.md) |  |
| FB-009 | to file (owner) | [6](ferrobridge-issues-v0.1.md) |  |
| FB-010 | to file (owner) | [15](ferrobridge-issues-v0.1.md) |  |
| FB-011 | to file (owner) | [4](ferrobridge-issues-v0.1.md) |  |
| FB-012 | to file (owner) | [19](ferrobridge-issues-v0.1.md) |  |
| FB-013 | won't file | — | Both libclangs gave the same bridge for every header used; the README already says to use Homebrew LLVM, and `doctor` names the version it found |
| FB-014 | to file (owner) | [10](ferrobridge-issues-v0.1.md) |  |
| FB-015 | to file (owner) | [5](ferrobridge-issues-v0.1.md) |  |
| FB-016 | to file (owner) | [14](ferrobridge-issues-v0.1.md) |  |
| FB-017 | to file (owner) | [8](ferrobridge-issues-v0.1.md) | One issue with FB-003 |
| FB-018 | to file (owner) | [17](ferrobridge-issues-v0.1.md) |  |
| FB-019 | to file (owner) | [16](ferrobridge-issues-v0.1.md) |  |
| FB-020 | to file (owner) | [18](ferrobridge-issues-v0.1.md) |  |
| FB-021 | to file (owner) | [11](ferrobridge-issues-v0.1.md) |  |
| FB-022 | to file (owner) | [12](ferrobridge-issues-v0.1.md) |  |

## Summary numbers (from the M0 measurement)
| Library | Bound without config / total | With annotations | Reachable from safe Rust (raw → annotated) | Annotation lines | Facade (functions / lines) |
|---|---|---|---|---|---|
| wjwwood/serial | 46 / 71 (65%) | 49 / 71 (69%) | 13 → 45 / 71 (18% → 63%); with the facade 51 / 71 (72%) | 1 (+2 for the facade) | 8 items / 51 lines |
| Paho MQTT C++ (4 headers) | 72 / 207 (35%) | 80 / 207 after following the tool's advice (13 headers, `[templates]`) | 57 → 65 / 207 (28% → 31%); connect, subscribe, publish, receive: none | 0 on the raw API (a one-line class promise would be false: `client` keeps a callback reference); 2 for the facade | `Session` + `Received`: 12 items / 94 lines; all four operations reachable, tested against `mosquitto` |

Predicted before the measurement and confirmed: FB-001 (`size_t`), FB-006 (fields of classes that are not value types), FB-009 (overload names), FB-010 (default arguments), FB-011 (`!Send`), FB-014 (no link helper in `ferrobridge-build`), FB-015 (free functions take `Pin<&mut ffi::T>`). Not predicted: FB-003, FB-004, FB-005, FB-007, FB-008, FB-012, FB-013, FB-016, FB-017, FB-018, FB-019, FB-020.
