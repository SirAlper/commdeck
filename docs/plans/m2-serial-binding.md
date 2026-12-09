# Plan: Milestone 2 — Serial binding

**Source PRD**: `docs/prd/commdeck.prd.md`
**Selected Milestone**: M2 — Serial binding: a safe Rust serial API round-trips bytes on a virtual port pair.
**Complexity**: Medium
**Status**: complete (2026-12-09). Plan approved by the owner on 2026-12-08, with the MPL-2.0 exception for `serialport`; CI green on pull request #2.

## Summary
Create `commdeck-serial`, the first binding crate: wjwwood/serial bound with ferrobridge 0.3 through the M0 facade, with the generated code committed in a private module (ADR-0002), and a small safe API (`SerialConfig`, `SerialPort`, `list_ports`) that hides every `ffi`, `Pin` and `cxx` type. The pure Rust `serialport` crate implements the same API as a second backend, and one conformance suite runs against both over a `socat` pty pair: the differential test ADR-0002 promised. CI builds without libclang and checks that regenerating the committed code changes nothing (ADR-0003).

No UI and no threads yet: the `Driver` trait, its thread and the terminal come in M3. Every ferrobridge friction met on the way goes to the feedback log at once.

## Patterns to Mirror
| Category | Source | Pattern |
|---|---|---|
| Build script | `docs/plans/m0-measurement.md` T0.4 (`build.rs`) | `Build::committed(dir).include_dir(..).file(..)`, vendored sources per OS, frameworks linked by hand on macOS (FB-014). Use `CARGO_CFG_TARGET_OS`, not `cfg!(target_os)` (the build script runs on the host) |
| Generation | `measure/serial/measure.sh` (the `facade` run) | `ferrobridge generate serial.h serial_ext.h --include-as … --config ferrobridge.toml -- -I …`; one bridge, two headers |
| Annotations | `measure/serial/ferrobridge.toml` | `keeps_references = false` on `serial::Serial` and the two `slice` hints, each citing `file:line` |
| Facade | `measure/serial/serial_ext.h/.cc` | Fixed-width types, no overloads, free functions taking `serial::Serial&`, readable `out_of_range` messages; each function tagged with the finding it works around (ADR-0002 rule 2) |
| Lints | `Cargo.toml` `[workspace.lints]` | The binding crate copies the workspace lints but sets `unsafe_code = "deny"` instead of `forbid`, and allows it (and any lint the generated code trips) only on `mod generated` |
| Errors | architecture §6, ADR-0002 rule 1 | `thiserror` enum `SerialError { kind, message }`; `ferrobridge::Error` text (C++ item name and `what()`) is kept in `message`, the type never leaks |
| Tests | `crates/commdeck/src/app.rs` | Unit tests in the crate; integration tests in `tests/`; a fixture that skips with a printed reason when `socat` is missing |
| CI | `.github/workflows/ci.yml` | One job per concern, both OSes for build and tests |
| Friction log | `docs/ferrobridge-feedback.md` | `FB-NNN`, severity, workaround; Turkish copy with the same ids |

## Files to Change
| File | Action | Why |
|---|---|---|
| `vendor/serial` → `crates/commdeck-serial/vendor/serial` | MOVE (`git mv` of the submodule) | The architecture keeps vendored C++ under its binding crate |
| `crates/commdeck-serial/Cargo.toml` | CREATE | Features `fb` (default: `cxx`, `ferrobridge`, `ferrobridge-build`) and `serialport`; own `[lints]` |
| `crates/commdeck-serial/build.rs` | CREATE | Compiles the committed shim, the facade and the vendored sources when `fb` is on |
| `crates/commdeck-serial/ferrobridge.toml` | CREATE | The annotations from M0 with their citations |
| `crates/commdeck-serial/cpp/serial_ext.{h,cc}` | MOVE from `measure/serial/` + FB tags | The facade |
| `crates/commdeck-serial/src/generated/{bridge.rs,shim.h,shim.cc}` | CREATE (generated, committed) | ADR-0002/0003 |
| `crates/commdeck-serial/src/{lib.rs,config.rs,error.rs,backend/{mod.rs,fb.rs,serialport.rs}}` | CREATE | Safe API and the two backends |
| `crates/commdeck-serial/tests/{conformance.rs,support/mod.rs}` | CREATE | The `socat` fixture and the suite run per backend |
| `scripts/regen-serial.sh` | CREATE | The exact generation command (used by CI too) |
| `measure/serial/measure.sh`, `measure/serial/ferrobridge.toml` | UPDATE | New paths of the vendored sources and the facade |
| `Cargo.toml`, `deny.toml` | UPDATE | Workspace dependencies (`cxx`, `ferrobridge`, `ferrobridge-build`, `serialport`, `thiserror`); a license exception for `serialport` (MPL-2.0, see Risks) |
| `.github/workflows/ci.yml` | UPDATE | Submodule checkout, `socat`, the `serialport` backend run, the regeneration check |
| `docs/adr/0003-committed-bindings-and-regeneration-check.md`, `docs/adr/README.md` | CREATE / UPDATE | The decision on committed bindings |
| `docs/ferrobridge-feedback.md` (+ Turkish copy) | UPDATE | Every friction |
| `AGENTS.md`, `README.md` | UPDATE | Layout, commands, Linux packages |

## Tasks

### T2.1 — The binding crate builds without libclang · done 2026-12-09
- **Action**:
  1. Move the submodule; update `measure/` paths; `measure/serial/measure.sh` still prints the M0 numbers (TOTAL 71; facade 49 bound).
  2. `scripts/regen-serial.sh`: `ferrobridge generate` (CLI pinned to 0.3.0) on `serial.h` + `cpp/serial_ext.h` into `src/generated/`, `--config ferrobridge.toml`.
  3. `build.rs`: when `fb` is on, `Build::committed("src/generated")`, include dirs, `serial.cc`, `impl/unix.cc`, `list_ports_{osx,linux}.cc`, `cpp/serial_ext.cc`, C++17; `IOKit` and `CoreFoundation` on macOS.
  4. `lib.rs`: `#[path = "generated/bridge.rs"] mod generated;` with `#[allow(unsafe_code, …)]` only there. Record which lints the generated code trips under the workspace's clippy and `missing_docs` settings (a finding if any).
- **Result**: the submodule, the facade and the annotations moved into the crate; `measure/serial/measure.sh` prints the M0 numbers unchanged (TOTAL 71; facade 49 bound, 25 skipped). The committed bridge is 1 823 lines (`bridge.rs` 1 612, `shim.h` 91, `shim.cc` 120). No crate in the build graph depends on libclang; a clean build with `LIBCLANG_PATH=/nonexistent` succeeds. **The generated code passes every workspace lint** (clippy `all`, `unwrap_used`, `undocumented_unsafe_blocks`, `missing_docs`) except `unsafe_code` (cxx's `unsafe extern`, expected) and `dead_code` (the safe API uses part of the bridge); only those two are allowed on `mod generated`. Found: `Build::committed` does not put its directory on the include path (FB-021). The vendored `IOMasterPort` deprecation (M0 T0.4) is silenced with `-Wno-deprecated-declarations` on macOS instead of warning on every build. Facade unchanged: 8 items, 51 lines of C++, 3 annotation lines.
- **Validate**: `LIBCLANG_PATH= cargo build -p commdeck-serial` (libclang hidden) succeeds; clippy `-D warnings` clean; a unit test pins the number of "not bound" items listed in `bridge.rs` (25 in M0), so a ferrobridge upgrade that binds more or less shows up.

### T2.2 — Regeneration check (ADR-0003) · done 2026-12-09
- **Action**: ADR-0003 (committed bindings; CLI version pinned to the runtime's minor version; regeneration checked in CI on Linux and macOS). CI job `regen` per OS: install libclang (`libclang-18-dev` / Homebrew `llvm`), `cargo install ferrobridge-cli --version 0.3.0 --locked`, run `scripts/regen-serial.sh`, `git diff --exit-code`.
- **Result so far**: regeneration is reproducible (twice the same files), and Apple's libclang 21 generates the same files as Homebrew's libclang 23; a hand edit of `bridge.rs` is undone by the script, so `git diff --exit-code` fails. **In CI, Linux (libclang 18) and macOS (Homebrew LLVM) regenerate exactly the committed files**: the output does not depend on the platform.
- **Validate**: locally, editing a line of `src/generated/bridge.rs` makes `scripts/regen-serial.sh && git diff --exit-code` fail. If Linux and macOS generate different code, that is a finding; the job then checks only the platform the committed code came from, and the difference is logged.

### T2.3 — The safe API (test first) · done 2026-12-09
- **Action**: `SerialConfig { path, baud_rate, data_bits, parity, stop_bits, flow_control, read_timeout }` with `Default` (115200 8N1, no flow control, 20 ms, as in architecture §3); `SerialPort::open(&SerialConfig) -> Result<SerialPort, SerialError>`, `read(&mut self, &mut [u8]) -> Result<usize>`, `write_all(&mut self, &[u8]) -> Result<()>`, `bytes_available()`, `list_ports() -> Result<Vec<PortDescription>>`. `SerialError` (`thiserror`): `NotFound`, `Io`, `InvalidConfig`, `Backend`, each with the backend's message. Unit tests first for the mapping from `SerialConfig` to the generated enums and to `serialport`'s types (every variant, both ways where it applies).
- **Result**: 13 mapping and error tests written first and seen failing, then passing. `SerialPort::open`/`open_with(Backend, …)`, `read`, `write_all`, `bytes_available`, `list_ports`/`list_ports_with`; `Backend::ALL` lists the enabled backends, the default first. `SerialPort` is `!Send` when `fb` is enabled (ADR-0001). ferrobridge's error keeps only `what()`, not the exception class, so a missing port is recognised from wjwwood's `ENOENT` text (FB-022). The `serialport` backend rejects mark/space parity and 1.5 stop bits with `InvalidConfig`.
- **Validate**: `cargo test -p commdeck-serial --lib` (mapping tests) passes; the public API contains no `cxx`, `ffi`, `Pin` or `ferrobridge` type (`cargo doc` of the crate shows none).

### T2.4 — Conformance over a `socat` pty pair (both backends) · done 2026-12-09
- **Action**: `tests/support`: start `socat -d -d pty,raw,echo=0,link=$T/a pty,raw,echo=0,link=$T/b`, wait for both links, kill on drop; skip with a printed reason when `socat` is missing. The suite is written once, generic over the backend (a crate-private trait), and instantiated for each enabled backend:
  - text and all 256 byte values round-trip A → B and B → A;
  - `bytes_available` sees pending bytes;
  - a read with nothing to read returns `Ok(0)` after the timeout (both backends must agree: `serialport` reports a timeout as an error, so the API normalises it; a difference found here is a finding for one side or the other);
  - `list_ports` returns without error (pty paths are not expected in it on macOS, M0 T0.3).
- **Validate**: `cargo test -p commdeck-serial` (default `fb`) and `cargo test -p commdeck-serial --no-default-features --features serialport` pass on macOS; both run in CI on Linux and macOS.

### T2.5 — Error paths · done 2026-12-09
- **Action**: tests: opening `/dev/does-not-exist` → `Err(NotFound or Io)` whose message carries the C++ exception text (`fb`) or the OS error (`serialport`); writing after the other end of the pty closes → `Err`, never a hang or a panic.
- **Result (T2.4 + T2.5)**: 7 conformance tests pass on macOS with both backends, 5 runs in a row, 0.07 s per run. The differential test found one difference on the first run, in `serialport`, not in ferrobridge: on macOS it sets every non-zero baud rate with the `IOSSIOSPEED` ioctl, which fails on a pty with `ENOTTY` ("Not a typewriter"; noted in serialport 4.10.1 `src/posix/termios.rs:93-97`). wjwwood/serial opens the same ptys at 115200. The tests open ptys with baud 0 for `serialport` on macOS (a pty has no line speed); real devices are unaffected. Both backends agree on everything else: timeouts (`Ok(0)` after ~20 ms), empty reads and writes, a missing port (`NotFound`), writes after the other side is gone (`Io` within the time limit, no hang).
- **Validate**: both tests pass with both backends.

### T2.6 — CI, docs, logs · done 2026-12-09
- **Action**: CI: `actions/checkout` with `submodules: true`; `socat` (apt / brew); a `serialport` backend run; the `regen` job. `serialport` without its default `libudev` feature if port listing works without it on Linux (no `libudev-dev` on users' machines); otherwise add `libudev-dev` to the Linux packages and the README. `AGENTS.md` and `README.md`: layout, `git submodule update --init`, commands. Facade size and annotation lines recorded in this plan (M0: 8 items / 51 lines, 3 annotation lines).
- **Result so far**: CI checks out the submodule, installs `socat`, runs clippy and tests with all features and with `serialport` alone, and the `regen` job; `serialport` is used without `libudev` (Linux lists ports from sysfs, `src/posix/enumerate.rs:643`), so no new system package. `deny.toml` allows MPL-2.0 for `serialport` only; ADR-0005 records it. Every CI command passes locally on macOS, including `cargo +1.95 check --all-features`. On pull request #2 all six jobs passed on the first run: both backends' pty tests on Linux and macOS, wjwwood/serial compiled on Linux, and the regeneration check on both platforms.
- **Validate**: CI green on both OSes; `cargo deny check` passes.

## Validation
```bash
git submodule update --init
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
cargo test -p commdeck-serial --no-default-features --features serialport
LIBCLANG_PATH=/nonexistent cargo build -p commdeck-serial      # no libclang needed
scripts/regen-serial.sh && git diff --exit-code                 # committed code is current
measure/serial/measure.sh                                       # M0 numbers unchanged
cargo deny check
```

## Risks
| Risk | Likelihood | Mitigation |
|---|---|---|
| `serialport` is MPL-2.0, outside the permissive allow-list of ADR-0005 | Certain | MPL-2.0 is file-level copyleft: using the crate unmodified puts no obligation on CommDeck's own code, and the source is public on crates.io. Allowed for this one crate with that reason in `deny.toml`, and recorded in ADR-0005. **The owner decides**; if not accepted, the second backend is dropped and the conformance suite runs on `fb` only |
| Generated code fails the workspace lints (`missing_docs`, clippy, `unsafe_code`) | Medium | Allow only on `mod generated`; each allowed lint is a finding |
| Linux and macOS generate different code | Low–medium | `regen` runs on both; a difference is logged and the check limited to one platform |
| wjwwood/serial fails to compile or to set termios on Linux ptys (unmaintained; `IOMasterPort` deprecated on macOS) | Medium | Standard baud only in tests; failures recorded; per ADR-0002, `serialport` becomes the default if the conformance tests cannot pass |
| The two backends disagree (timeouts, errors, flow control on ptys) | Medium | The API defines the behaviour; the difference is a finding for whichever side is wrong |
| `socat` timing (links appear late, buffered data) | Medium | Wait for both links; read with a deadline loop, never a single read |

## Acceptance
- [x] T2.1: `commdeck-serial` builds without libclang; the not-bound count is pinned by a test
- [x] T2.2: ADR-0003 accepted; the `regen` job fails on a hand edit
- [x] T2.3: safe API with mapping tests; no `ffi`/`cxx` type in the public API
- [x] T2.4: conformance suite passes on both backends over `socat`, on macOS and Linux
- [x] T2.5: error-path tests pass on both backends
- [x] T2.6: CI green; docs, facade size and the feedback log updated
