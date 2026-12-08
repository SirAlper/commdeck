# ferrobridge issue drafts for CommDeck v0.1

These are the issues to file in the ferrobridge repository for the findings in [`ferrobridge-feedback.md`](ferrobridge-feedback.md), one issue per draft, in the form of [`ferrobridge-issue-template.md`](ferrobridge-issue-template.md). The owner files them and puts each link in the feedback log's "Issue" column.

Every header below was run on 2026-12-09 with ferrobridge-cli 0.3.0, Homebrew libclang 23.1.6, macOS 26 (arm64): `ferrobridge generate demo.h --out-dir out` unless the draft says otherwise. The "Actual" lines are the tool's own output for the header as shown, with its backticks left out. A draft that covers several findings says so in its title line.

The order is by how much the finding cost CommDeck, the most first.

---

## 1. `size_t` blocks every buffer-based API (FB-001, FB-002)
**Severity in CommDeck**: 🟠 needs a workaround. A C++ facade with `uint32_t` was written only because of it.

```cpp
#include <cstddef>
namespace demo { std::size_t available(); }
```

**Actual**: `⚠ demo::available (demo.h:2): return type: std::size_t (unsigned long) may have a different width on different platforms; use a fixed-width type such as std::int64_t.`

**Expected**: `std::size_t` maps to `usize` (cxx supports it, and it is the type Rust uses for sizes). wjwwood/serial loses 12 of its 44 `Serial` members to it, including every `read` and `write`. Until then, the message should not advise a signed type for an unsigned one or a change to a header the user does not own; it could name a facade as the user's option.

**Workaround**: `crates/commdeck-serial/cpp/serial_ext.h` (8 items, 51 lines).

## 2. Per-overload annotations: a parameter annotation that does not fit one overload is an error (FB-008)
**Severity in CommDeck**: 🟠 needs a workaround (no configuration workaround exists).

```cpp
#include <cstdint>
#include <string>
namespace demo {
std::uint32_t read(std::uint8_t* buffer, std::uint32_t size);
std::uint32_t read(std::string& buffer, std::uint32_t size);
}
```
```toml
[functions."demo::read".params]
buffer = { slice = "size" }
```

**Actual** (`--config`): `✗ ... demo::read parameter buffer: slice can only be applied to pointer parameters.` and nothing is generated.

**Expected**: a key for one overload (for example the C++ signature, or an index), or a warning for the overloads the annotation does not fit (the README describes a warning). wjwwood/serial's `read` has 4 overloads and `write` 3, so their buffers cannot be annotated at all. In CommDeck's run each error was also printed twice; this small header prints it once.

## 3. Public fields of a class that is not a value type cannot be read (FB-006)
**Severity in CommDeck**: 🟠 needs a workaround.

```cpp
#include <string>
#include <vector>
namespace demo {
struct PortInfo { std::string port; std::string description; };
std::vector<PortInfo> list_ports();
}
```

**Actual**: `⚠ demo::PortInfo::port (demo.h:4): Direct access to fields is not supported yet; use accessor methods.` (and the same for `description`); `list_ports()` returns `UniquePtr<CxxVector<PortInfo>>` in the safe API, with no data reachable.

**Expected**: getters for public fields, or a Rust struct with `String` fields for a plain aggregate. "Use accessor methods" cannot be followed for a third-party library that has none.

## 4. No way to promise `Send` for an owning wrapper (FB-011)
**Severity in CommDeck**: 🟡 friction; it shaped the architecture (one thread per endpoint, the C++ object created and dropped on it).

```cpp
#include <cstdint>
#include <string>
namespace demo { class Port { public: explicit Port(const std::string& path, std::uint32_t baud); }; }
```

**Actual**: `Port` holds a `UniquePtr<ffi::Port>` and is `!Send`; there is no annotation to promise that the C++ object may move between threads.

**Expected**: an opt-in such as `[classes."demo::Port"] send = true`, documented as a promise like the other annotations. A device handle is a typical case: opened on one thread, used on an I/O thread.

## 5. Free functions taking `T&` bind as `Pin<&mut ffi::T>`, not on the owning wrapper (FB-015)
**Severity in CommDeck**: 🟡 friction. Every facade function has this shape, since methods cannot be added to a third-party class.

```cpp
#include <cstdint>
namespace demo {
class Port { public: Port(); };
std::uint32_t read_into(Port& port, std::uint8_t* buf, std::uint32_t len);
}
```
```toml
[functions."demo::read_into".params]
buf = { slice = "len" }
```

**Actual**: `pub fn read_into(port: ::core::pin::Pin<&mut ffi::Port>, buf: &mut [u8]) -> ::ferrobridge::Result<u32>`; callers write `read_into(port.pin_mut(), &mut buf)`, and `Pin` and `ffi::Port` are in the safe API.

**Expected**: the safe layer takes `&mut Port` (the wrapper), or binds a free function whose first parameter is `T&` as a method of `T`.

## 6. Annotating one overload renames the others (FB-009)
**Severity in CommDeck**: 🟡 friction.

```cpp
#include <cstdint>
namespace demo {
class Timeout { public: explicit Timeout(std::uint32_t ms); private: std::uint32_t ms_; };
class Port {
public:
  Port();
  void setTimeout(Timeout& timeout);
  void setTimeout(std::uint32_t ms);
private:
  class Impl;
  Impl* impl_;
};
}
```

**Actual**: without configuration only the `uint32_t` overload is bound, as `setTimeout`. With `[classes."demo::Port"] keeps_references = false` both are bound, as `setTimeout_mut_Timeout` and `setTimeout_u32`: code that called `setTimeout` breaks because of an annotation change.

**Expected**: stable names (the overload that was bound keeps its name), or a `rust_name` annotation to pin one.

## 7. A class with no bound constructor: its methods are counted as bound (FB-005)
**Severity in CommDeck**: 🟡 friction (misleading numbers in the M0 measurement).

```cpp
#include <cstddef>
namespace demo {
class Port {
public:
  explicit Port(std::size_t baud);
  bool isOpen() const;
  void close();
};
}
```

**Actual**: `✓ bound 1 classes, 0 enums, 0 constants and 2 functions/methods; skipped 1 items.` The two methods are generated, but no `Port` can be created from Rust. There is an `ℹ` line for classes with no public constructor, but none for a class whose public constructors all fail.

**Expected**: `ℹ demo::Port has no bound constructor: 2 methods are unreachable`, and those methods counted apart in the summary.

## 8. Only the first reason is reported, and advice ignores the next one (FB-003, FB-017)
**Severity in CommDeck**: 🟡 friction. On Paho, following the advice grew the bridge from 4 to 13 headers and the skipped items from 136 to 344, and connect, subscribe, publish and receive stayed unreachable.

```cpp
#include <cstddef>
#include <string>
namespace demo { std::size_t readline(std::string& line, std::size_t size, std::string eol); }
```

**Actual**: one warning, for `size`; the `std::size_t` return, the mutable `std::string&` and the `std::string` taken by value are not mentioned, and each fix only reveals the next reason.

**Expected**: every reason for the item in one warning, and advice ("add this header", "instantiate this template") only when it would make the item bindable.

## 9. The pointer advice says `borrowed` for an array (FB-004)
**Severity in CommDeck**: 🟡 friction; following the advice would be a wrong promise.

```cpp
#include <cstdint>
namespace demo { std::uint32_t write(const std::uint8_t* data, std::uint32_t size); }
```

**Actual** (`generate`): `parameter data: ... it must be annotated as borrowed in ferrobridge.toml (ferrobridge suggest prints a draft).` `borrowed` means a single object; the right answer here is `{ slice = "size" }`. `suggest` does print both lines for this header; in wjwwood/serial, where `size` is `size_t`, it printed nothing for these parameters.

**Expected**: `generate` names `{ slice = "…" }` when a pointer is followed by an integer parameter, and `suggest` prints the draft even when another reason blocks the item (with a note that it stays blocked).

## 10. `ferrobridge-build` cannot link a system library or framework (FB-014)
**Severity in CommDeck**: 🟡 friction.

**Setup**: wjwwood/serial's `list_ports_osx.cc` needs `IOKit` and `CoreFoundation`; the first test binary failed to link with 15 undefined `IO*`/`CF*` symbols.

**Expected**: `Build::link_lib` / `Build::link_framework`, or a line in the README's `build.rs` example showing `println!("cargo:rustc-link-lib=framework=IOKit")`.

**Workaround**: those `println!` lines in `crates/commdeck-serial/build.rs`.

## 11. `Build::committed(dir)` does not add `dir` to the include path (FB-021)
**Severity in CommDeck**: 🟡 friction, met twice (M0 and M2).

**Setup**: `ferrobridge_build::Build::new().committed("src/generated")` with the files generated by `ferrobridge generate --out-dir src/generated`.

**Actual**: cxx's generated `bridge.rs.cc` fails with `'shim.h' file not found` until `.include_dir("src/generated")` is added too.

**Expected**: `committed(dir)` puts `dir` on the include path, or its doc comment says to add it.

## 12. `ferrobridge::Error::Cpp` does not carry the exception's class (FB-022)
**Severity in CommDeck**: 🟡 friction.

**Setup**: wjwwood/serial throws `IOException`, `PortNotOpenedException` and `SerialException`. `Error::Cpp` gives the C++ item and `what()`.

**Expected**: the exception's dynamic type name (`typeid(e).name()`, demangled) in the error, so Rust can tell "port not found" from other errors without parsing text.

**Workaround**: match the text wjwwood formats for `ENOENT` (`"IO Exception (2):"`, `crates/commdeck-serial/src/backend/fb.rs`).

## 13. A class cannot be skipped (FB-007)
**Severity in CommDeck**: 🟡 noise (10 warnings for 3 exception classes).

```cpp
#include <exception>
#include <string>
namespace demo {
class PortError : public std::exception {
  std::string what_;
public:
  explicit PortError(const char* what);
  PortError(const PortError& other);
  const char* what() const noexcept override;
};
}
```

**Actual**: three warnings (inheritance, `char*` twice) and one bound item that safe Rust cannot use. `[classes."X"]` accepts only `keeps_references`; `skip` exists only for functions.

**Expected**: `[classes."X"] skip = true`, or exception classes recognised as such (their `what()` already reaches `Err`).

## 14. One annotation file cannot serve two bridges (FB-016)
**Severity in CommDeck**: 🟡 friction (measuring the raw library against the facade).

```cpp
#include <cstdint>
#include <string>
namespace demo { class Port { public: explicit Port(const std::string& path = "", std::uint32_t baud = 9600); }; }
```
```toml
[functions."demo::read_into".params]
buf = { slice = "len" }
```

**Actual**: `✗ ... demo::read_into was not found in the header. Write the full C++ name: ...`; the name is already full, the function is simply in another bridge's header. `--config` takes one file.

**Expected**: a warning when an annotated name is not in this bridge, or several `--config` files.

## 15. Default arguments are not modelled (FB-010)
**Severity in CommDeck**: 🟡 friction.

```cpp
#include <cstdint>
#include <string>
namespace demo { class Port { public: explicit Port(const std::string& path = "", std::uint32_t baud = 9600); }; }
```

**Actual**: `pub fn new(path: &str, baud: u32) -> ::ferrobridge::Result<Port>`; wjwwood/serial's `Serial::new` takes all 7 arguments, where C++ gives defaults for 6.

**Expected**: a constructor per useful arity, or a builder, or at least a note in the README's limits.

## 16. `static constexpr` class members are not constants (FB-019)
**Severity in CommDeck**: 🟡 friction.

```cpp
namespace demo {
constexpr int NS_QOS = 1;
class Message { public: static constexpr int DFLT_QOS = 0; Message(); };
}
```

**Actual**: `NS_QOS` becomes `pub const NS_QOS: i32 = 1;`, but `⚠ demo::Message::DFLT_QOS (demo.h:3): Global and static variables are not supported yet.`

**Expected**: class-scope `static constexpr` numbers become constants like namespace-scope ones; until then the README says that only namespace scope is covered.

## 17. A `std` type behind a library alias is called "a standard library type" by the alias's name (FB-018)
**Severity in CommDeck**: 🔵 message.

```cpp
#include <memory>
namespace demo {
class Message { public: Message(); };
using message_ptr = std::shared_ptr<Message>;
void publish(message_ptr msg);
}
```

**Actual**: `⚠ demo::publish (demo.h:5): parameter msg: message_ptr: This standard library type is not supported yet.`

**Expected**: the message names the type behind the alias: "`message_ptr` (`std::shared_ptr<demo::Message>`) is not supported yet".

## 18. The README's "Known limits" leave out what blocks most of Paho (FB-020)
**Severity in CommDeck**: 🔵 documentation.

On Paho MQTT C++ (4 headers, 207 items), the reasons that block most items are not in the README: classes taken by value (32 items after following the advice), rvalue references (13), `std::shared_ptr`/`std::variant`/`std::function`/`std::chrono` (21), member function templates with `std::chrono` (10). A user learns these limits only from the warnings. See the M0 report, `docs/plans/m0-measurement.md`.

## 19. `generate` panics when its output pipe closes (FB-012)
**Severity in CommDeck**: 🟡 friction.

**Command**: `ferrobridge generate demo.h --out-dir out 2>&1 | head -1` with any header that gives two or more warnings (for example the one in draft 13).

**Actual**: exit code 101 (a panic writing warnings to the closed pipe); the files are written. `ferrobridge parse demo.h | head -1` exits 0.

**Expected**: exit 0, or the usual SIGPIPE exit, without a panic.

## 20. `ferrobridge-build` has no place for C sources (FB-023)
**Severity in CommDeck**: 🟡 friction. Found in M6 (v0.2), after the rest of this list.

**Setup**: Paho MQTT C++ is built on Paho C. `Build::file` is documented as "a user C++ source", and every file goes through `cxx_build` with the C++ standard.

**Expected**: a way to add C sources (`Build::c_file`, compiled as C with the same include paths and defines), or a README example with a second `cc::Build` for a C dependency.

**Workaround**: a `cc::Build` for Paho C's 26 files next to `ferrobridge_build::Build` (`crates/commdeck-mqtt/build.rs`).

---

## Not filed
- **FB-013** (`doctor` reports ✓ for Apple's libclang): both libclangs gave the same bridge for every header CommDeck used, the README already says to use Homebrew LLVM on macOS, and `doctor` names the version it found (`Apple clang version 21.0.0`). Filed only if a header shows a difference.
