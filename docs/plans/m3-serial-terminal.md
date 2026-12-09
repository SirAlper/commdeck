# Plan: Milestone 3 — Serial terminal

**Source PRD**: `docs/prd/commdeck.prd.md`
**Selected Milestone**: M3 — Serial terminal: the user can talk to a serial device from a window.
**Complexity**: Large
**Status**: complete (2026-12-09). Approved by the owner on 2026-12-09 (all remaining milestone plans approved together).

## Summary
Build the first real feature on the skeleton: the endpoint runtime of `commdeck-core` (ADR-0001: a `Driver` trait that is not `Send`, one OS thread per endpoint, bounded channels to the UI), a `SerialDriver` over M2's `SerialPort`, and a serial terminal in the window. The user picks or types a port, sets baud rate and framing, opens it, sends text or hex with a chosen line ending, sees what arrives as text or hex with timestamps, and saves the log. Port I/O never runs on the UI thread, and closing the window leaves no thread behind.

For ferrobridge, M3 is the first time a bound C++ object lives on a worker thread for the life of a UI session: thread confinement (FB-011), shutdown and errors under real use are recorded.

## Patterns to Mirror
| Category | Source | Pattern |
|---|---|---|
| Views | `crates/commdeck/src/app.rs` | State struct + pure `fn ui(&mut self, ui: &mut egui::Ui)`; `egui_kittest` tests query by label |
| Serial API | `crates/commdeck-serial/src/port.rs` | `SerialPort::open_with(Backend, &SerialConfig)`, `read` returns `Ok(0)` on timeout, `SerialError { kind, message }` |
| Pty tests | `crates/commdeck-serial/tests/support/mod.rs` | `PtyPair::start()` skips with a printed reason when `socat` is missing; `read_up_to` with a deadline, never a single read |
| Errors | `crates/commdeck-serial/src/error.rs`, architecture §6 | `thiserror` in libraries, kind + message; `anyhow` only in `main` and file saving |
| Threads | ADR-0001 | `spawn` moves only the `Spec` to the new thread; the C++ object is created, used and dropped there; no `unsafe impl Send` |
| Lints | `Cargo.toml` | Workspace lints; no `unwrap`/`expect` outside tests |
| Friction log | `docs/ferrobridge-feedback.md` | Every ferrobridge friction at once, with an FB id, in both logs |

## Files to Change
| File | Action | Why |
|---|---|---|
| `crates/commdeck-core/src/{lib.rs,frame.rs,driver.rs,runtime.rs}` | CREATE | `Frame`, `Stamped`, `Command`, `Control`, `Event`, `Status`, `EndpointError`; the `Driver` trait; `spawn` and `EndpointHandle` |
| `crates/commdeck-core/src/testkit.rs` (`cfg(any(test, feature = "testkit"))`) | CREATE | `MockDriver` for runtime tests (architecture §7) |
| `crates/commdeck-serial/src/driver.rs` | CREATE | `SerialDriver: commdeck_core::Driver` over `SerialPort` |
| `crates/commdeck/src/{app.rs,serial_view.rs,hex.rs,log.rs}` | CREATE / UPDATE | Side panel with the modules, the serial terminal, hex parsing/formatting, the ring-buffer log and its export |
| `crates/commdeck/src/main.rs` | UPDATE | `tracing` subscriber (`EnvFilter`, stderr); a repaint waker for the runtime |
| `Cargo.toml`, `deny.toml` | UPDATE | `crossbeam-channel` 0.5.17, `bytes` 1.12.2, `tracing` 0.1.44, `tracing-subscriber` 0.3.23, `jiff` 1.1.0 (timestamps), `rfd` 0.18.0 (save dialog), `anyhow`; licenses checked by `cargo deny` |
| `crates/commdeck/tests/terminal.rs` | CREATE | End to end: the terminal opens a `socat` pty, sends, and shows what the other end sent |
| `docs/plans/m3-serial-terminal.md`, `AGENTS.md`, `README.md` | UPDATE | Results, layout, how to try it with `socat` |

## Tasks

### T3.1 — The endpoint runtime in `commdeck-core` (test first)
- **Action**: architecture §2–§3 in code, kept to what M3 uses:
  - `Frame { data: Bytes }` (peer and MQTT metadata come with M5/M6), `Stamped<T> { wall: jiff::Timestamp, mono: Instant, value: T }`;
  - `Command::{Send(Frame), Control(Control), Close}` (`Control::{Dtr(bool), Rts(bool)}` reserved, rejected by drivers that lack it); `Event::{Opened, Rx(Stamped<Frame>), Tx(Stamped<Frame>), Status(Status), Error(EndpointError), Closed}`; `Status::Dropped(u64)`;
  - `trait Driver: Sized { type Spec: Send + 'static; fn open(spec) -> Result<Self, EndpointError>; fn poll(&mut self, budget, out: &mut Vec<Event>) -> Result<(), EndpointError>; fn send(&mut self, frame) -> Result<(), EndpointError>; fn control(&mut self, c) -> Result<(), EndpointError>; }`;
  - `spawn::<D>(spec, waker) -> EndpointHandle`: the thread opens the driver, loops poll → drain commands → publish, and ends on `Close`, on a dropped handle, or on an error from `open`; a panic in the driver becomes `Event::Error(kind = Crashed)` then `Closed`; events go through a bounded channel (default 4 096); when it is full, the oldest are dropped and counted, and a `Status::Dropped(n)` follows; the waker runs after each batch;
  - `EndpointHandle { send(Command), events() -> &Receiver<Event>, close_and_join() }`, and `Drop` closes and joins. One subscriber in M3; M7 adds more for bridges.
- **Mirror**: ADR-0001; `MockDriver` (scripted reads, recorded writes, optional panic).
- **Validate** (written first, `MockDriver`): open → `Opened`; scripted reads arrive as `Rx` in order; `Send` reaches the driver and comes back as `Tx`; `Close` → `Closed` and the thread is joined; dropping the handle joins the thread; a panic → `Error(Crashed)` + `Closed`, the process lives; a consumer that does not read → `Dropped(n)` with the newest events kept; the waker is called.

### T3.2 — `SerialDriver`
- **Action**: `commdeck-serial` depends on `commdeck-core`; `SerialSpec { config: SerialConfig, backend: Backend }`; `open` creates `SerialPort` on the endpoint thread (so the C++ object never crosses threads), `poll` reads up to 4 KiB with the port's 20 ms timeout, `send` = `write_all`; `SerialError` → `EndpointError` (`NotFound`, `Io`, `InvalidConfig`, `Backend` keep their kinds and text).
- **Validate**: over `PtyPair`, for every enabled backend: spawn the driver on end A, write to end B with a plain `SerialPort` → `Rx` with the bytes; `Send` on A → bytes at B; a missing port → `Error(NotFound)` + `Closed`.

### T3.3 — The shell and the serial form
- **Action**: a left side panel with the modules: "Serial terminal" (active); "Connections", "TCP/UDP" and "Bridges" shown disabled with the milestone they come in. The serial form: a port picker filled from `list_ports()` (refresh button) with a free-text path (ptys and unlisted devices), baud rate (common rates + free number), data bits, parity, stop bits, flow control; validation inline (an empty path, a baud rate of 0 or not a number); Open/Close; errors from the driver shown under the form with the backend's text.
- **Validate**: unit tests of the form state (`SerialForm::to_config() -> Result<SerialConfig, FieldErrors>`); an `egui_kittest` test: an empty path shows the inline error and Open is disabled.

### T3.4 — Send and receive views
- **Action**: send box: text or hex mode, line ending (none, LF, CR, CRLF; appended in text mode only), Enter sends, history of the last 50 lines (Up/Down). Receive view: text (lossy UTF-8, control characters shown as `␍`/`␊`-style symbols) or hex dump (offset, 16 bytes, ASCII column), timestamps on/off, sent data shown in another colour, autoscroll with "pause on scroll up". Pure functions: `hex::parse("48 65 6c 0x6c 6F") -> Result<Vec<u8>, HexError>`, `hex::format`.
- **Validate**: hex parser and formatter tests (odd length, invalid digit with its position, spaces/newlines/`0x`, empty input, round trip of all 256 values); rendering helpers tested without egui.

### T3.5 — Log ring buffer and "Save log"
- **Action**: the terminal keeps the last 100 000 entries (`Stamped<Direction, Bytes>`) in a ring buffer; the view draws only visible rows (`ScrollArea::show_rows`). "Save log" opens a save dialog (`rfd`) and writes plain text, one line per entry: ISO 8601 timestamp with offset, `RX`/`TX`, text or hex as shown. Write errors are shown in the window.
- **Validate**: ring buffer tests (capacity, order, the oldest dropped first, a dropped count); `log::write_to(&mut impl Write)` writes, and reading the text back gives the entries (no dialog in tests).

### T3.6 — End to end, threads and tracing
- **Action**: `crates/commdeck/tests/terminal.rs`: with `PtyPair`, drive the app state (and, where `egui_kittest` allows, the UI: type the path, press Open, type a line, press Send), then read it at the other end and write back; the receive log shows it. `main.rs`: `tracing_subscriber` with `EnvFilter` (`RUST_LOG`) to stderr; the endpoint threads log open/close/errors at `info`/`warn`. Closing the window closes all endpoints and joins their threads before `run_native` returns.
- **Validate**: the end-to-end test passes on macOS and Linux CI; a test asserts that dropping the app joins every endpoint thread (the runtime exposes a live-thread count for tests); a manual check with a real USB-serial device if one is at hand (recorded either way).

### T3.7 — CI, docs, logs
- **Action**: no new system package is expected (`rfd` uses the XDG portal over D-Bus on Linux, pure Rust); `cargo deny` for the new crates; README: how to try the terminal with `socat`; plan results; any ferrobridge friction in both logs.
- **Validate**: CI green on both OSes; `cargo deny check` passes.

## Validation
```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features            # runtime, driver, form, hex, log, end to end (socat)
RUSTDOCFLAGS=-D warnings cargo doc --workspace --no-deps --all-features
cargo deny check
cargo run -p commdeck                            # manual: socat pty pair, type in one end, see it in the window
```

## Risks
| Risk | Likelihood | Mitigation |
|---|---|---|
| A blocking read freezes the UI | Low (by design) | All port I/O on the endpoint thread; the UI only drains a channel each frame |
| A thread outlives the window (C++ object never dropped) | Medium | `Drop` on the handle closes and joins; a test counts live endpoint threads |
| `egui_kittest` cannot drive text input and buttons well enough for the end-to-end test | Medium | Test the state layer end to end; keep `egui_kittest` for rendering checks (architecture §7 allows this) |
| `rfd`'s XDG portal is missing on some Linux desktops | Medium | Show the error and fall back to a path text field |
| 100 000 log entries make the view slow | Medium | `show_rows` virtualisation; measure frame time with a flood from `socat` |
| Pty timing in CI (Linux) | Medium | Deadlines, not sleeps; the M2 fixture |
| ferrobridge wrappers misbehave on a worker thread or at shutdown | Low | That is a finding; the runtime test with the `fb` driver covers open/close cycles |

## Acceptance
- [x] T3.1: runtime tests pass with `MockDriver` (order, commands, close, drop, panic, dropped events, waker)
- [x] T3.2: `SerialDriver` passes the pty tests with both backends
- [x] T3.3: form validation tests and the inline-error UI test pass
- [x] T3.4: hex parser/formatter tests pass
- [x] T3.5: ring buffer and log export tests pass
- [x] T3.6: end-to-end pty test passes; no endpoint thread is left after the app closes
- [x] T3.7: CI green; docs and logs updated

## Results (2026-12-09)

**What was built**
- `commdeck-core`: `Frame`, `Stamped`, `Command`, `Event`, `Status`, `EndpointError`, the `Driver` trait and `spawn`/`EndpointHandle` (ADR-0001). Every driver call runs under `catch_unwind`; a panic becomes `Error(Crashed)` then `Closed`. When the bounded event channel (4 096) is full the oldest events are dropped and counted; `Status::Dropped(n)` is only queued when there is room, so a report never evicts data. `live_endpoint_threads()` counts running endpoint threads. 9 tests with `MockDriver` (feature `testkit`).
- `commdeck-serial`: `SerialDriver` / `SerialSpec`; the `SerialPort` (and with it the C++ `serial::Serial` object for the `fb` backend) is created, used and dropped on the endpoint thread. Pty tests for every enabled backend.
- `commdeck` is now a library plus a thin binary, so the end-to-end test drives the real view: `app` (module side panel; Connections, TCP/UDP and Bridges disabled with their milestone), `serial_form` (validation, port picker, backend picker when both backends are built), `terminal` (open/close, send box with text/hex, line ending and a 50-line history, receive view with text or hex dump, timestamps, Tx in another colour, stick-to-bottom scrolling, "Save log…" via `rfd`), `hex`, `log`. Features `fb` (default) and `serialport` pass through to `commdeck-serial`.
- `main.rs`: `tracing_subscriber` with `RUST_LOG` (default `info`) to stderr; endpoint open/close/errors are logged.

**Tests**: 26 unit and `egui_kittest` tests in `commdeck`, 2 end-to-end tests over a `socat` pty pair (`crates/commdeck/tests/terminal.rs`: Open is clicked in the UI, a line is sent with the Send button, it arrives at the other end, the reply shows in the log, the saved log has one line per entry, and dropping the app leaves `live_endpoint_threads() == 0`; a missing port shows the backend's text). All green with `--all-features` and with `serialport` alone.

**Measurements**: with a full log (100 000 entries) one frame of the view costs 0.10 ms as text and 0.19 ms as a hex dump (release build, layout only, `egui_kittest`; `cargo test --release -p commdeck --test terminal -- --ignored --nocapture`). The hex view rebuilds its row index every frame; that is cheap enough not to cache.

**Deviations from the plan**
- Control characters are shown as ASCII escapes (`\r`, `\n`, `\t`, `\0`, `\xNN`, `\\`), not as U+2400 symbols: egui's default fonts (Hack, Ubuntu) have no glyphs for that block, and `egui_kittest`'s missing-glyph check caught it. Invalid UTF-8 bytes are escaped the same way instead of becoming U+FFFD, so nothing is lost in the view or the saved log.
- `"0x"` with no digits is reported as an invalid digit at the `x` (a prefix needs digits after it).
- No real USB-serial device was at hand for the manual check; everything ran over `socat` ptys.
- The `rfd` fallback (a path text field when no XDG portal exists) is not built: a missing portal makes the dialog return nothing, which the view treats as "cancelled". Recorded for M8 packaging.

**ferrobridge**: nothing new. The bound `serial::Serial` lives on a worker thread for a whole session, opened, used and dropped there, with no issue; errors keep the FB-022 limitation (the exception class is lost, `NotFound` is recognised by the message prefix).
