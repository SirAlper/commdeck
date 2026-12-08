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
| FB-005 | 2026-12-08 | serial | A class whose constructors are all unbound gets no owning wrapper, yet its methods count as bound: without configuration the summary says "38 functions/methods", 29 of them `Serial` methods that safe Rust cannot reach (and the exception classes' copy constructors, which need an `&ffi::X` that cannot be obtained). Nothing says the class cannot be created. Proposal: "`X` has no bound constructor: N methods are unreachable", and count them apart | 🟡 | Notice the missing `pub struct Serial` in `bridge.rs` | |
| FB-006 | 2026-12-08 | serial | `PortInfo` (three public `std::string` fields) is not a value type, so its fields are unreadable ("use accessor methods": the library has none). `list_ports()` returns `UniquePtr<CxxVector<ffi::PortInfo>>`, a cxx type in the safe API, with no data reachable. Proposal: getters for public fields of classes that are not value types, or a Rust struct with `String` fields | 🟠 | Facade: `list_port_*()` returning `std::vector<std::string>` (T0.5) | |
| FB-007 | 2026-12-08 | serial | The three exception classes (`std::exception` subclasses, 11 items) produce 10 warnings and bind only unusable items. A class cannot be left out: `[classes."X"]` accepts only `keeps_references`, `skip` exists only for functions. Proposal: `[classes."X"] skip = true`, or recognize exception classes (their `what()` already reaches `Err`) | 🟡 | Ignore the noise | |
| FB-008 | 2026-12-08 | serial | An annotation key applies to every overload with that name, and a parameter annotation that does not fit one overload is an **error** (the README describes a warning). `read` has 4 overloads and `write` 3, so `buffer = { slice = "size" }` / `data = { slice = "size" }` cannot be written at all; there is no key for one overload. Each error is also printed twice | 🟠 | Facade (no configuration workaround) | |
| FB-009 | 2026-12-08 | serial | Enabling one annotation renamed a function that was already bound: without configuration the `uint32_t` overload of `setTimeout` was the only one bound and was called `setTimeout`; once `keeps_references = false` also binds `setTimeout(Timeout&)`, it becomes `setTimeout_u32_u32_u32_u32_u32` (and the other `setTimeout_mut_Timeout`). Code using the bridge breaks on an annotation change, and there is no `rust_name` to pin a name. Names otherwise stay C++ camelCase (`isOpen`, `getPort`) | 🟡 | Hide the generated names behind CommDeck's own API | |
| FB-010 | 2026-12-08 | serial | Default arguments are not modelled: `Serial::new` takes all 7 arguments (C++ gives defaults for 6), `Timeout::new` all 5 | 🟡 | The driver passes every argument from `SerialSpec`; `Timeout` is a value type and can be built as a struct literal | |
| FB-011 | 2026-12-08 | serial | The owning wrapper `Serial` is `!Send` and there is no annotation to promise it (checked in the generated `bridge.rs`). A device handle that cannot move to an I/O thread forces a design around it | 🟡 | Construct and drop the C++ object on its own thread (architecture §2) | |
| FB-012 | 2026-12-08 | — | `ferrobridge generate … 2>&1 \| head` exits with 101: it panics writing warnings to the closed pipe (the files are written). `parse \| head` exits 0 | 🟡 | Do not pipe the output into `head` | |
| FB-013 | 2026-12-08 | — | Without `LIBCLANG_PATH`, `ferrobridge doctor` reports ✓ for Apple's libclang (clang 21), while the README says to use Homebrew LLVM on macOS. For `serial.h` both give the same bridge. `doctor` could say whether the loaded libclang can read the SDK's `<string>`/`<vector>` | 🔵 | Use Homebrew LLVM as the README says | |

## Summary numbers (from the M0 measurement)
| Library | Bound without config / total | With annotations | Reachable from safe Rust (raw → annotated) | Annotation lines | Facade (functions / lines) |
|---|---|---|---|---|---|
| wjwwood/serial | 46 / 71 (65%) | 49 / 71 (69%) | 13 → 45 / 71 (18% → 63%) | 1 | T0.5 |
| Paho MQTT C++ | ? | ? | ? | ? | ? |

Predicted before the measurement and confirmed: FB-001 (`size_t`), FB-006 (fields of classes that are not value types), FB-009 (overload names), FB-010 (default arguments), FB-011 (`!Send`). Not predicted: FB-003, FB-004, FB-005, FB-007, FB-008, FB-012, FB-013.
