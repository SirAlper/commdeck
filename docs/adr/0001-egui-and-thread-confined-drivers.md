# ADR-0001: egui/eframe for the UI; drivers confined to their own OS threads, no async runtime

**Date**: 2026-12-08
**Status**: accepted (2026-12-08)
**Deciders**: Alper (project owner)

## Context

CommDeck is a desktop tool for macOS and Linux (Windows later) that shows live traffic of a few endpoints at once: serial ports, TCP/UDP sockets and, in v0.2, MQTT. Two of its drivers are C++ libraries bound with ferrobridge (ADR-0002), and both C++ APIs block: wjwwood/serial reads with a timeout, Paho's facade waits in `try_receive(timeout_ms)`. ferrobridge's wrappers are `!Send` (FB-011): a C++ object must be created, used and dropped on one thread. The application has tens of endpoints at most, not thousands, and its views are lists, terminals and forms that change many times a second.

## Decision

**UI**: egui through eframe (0.38). The views are thin: state structs plus a pure `fn ui(&mut self, ui: &mut egui::Ui)`, tested with `egui_kittest` without a GPU.

**Concurrency**: plain OS threads and `crossbeam-channel`, no tokio. One thread per endpoint, one per bridge, one for the connections snapshot.
- `commdeck-core` defines a `Driver` trait that is **not** `Send`: `open(spec)`, `poll(budget, out)`, `send(frame)`, `control(c)`. Only its `Spec` (plain data) crosses threads.
- `spawn::<D>(spec, waker)` moves the spec to a new thread, where `D::open` creates the C++ object; it never moves again, so CommDeck never writes `unsafe impl Send`. The thread loops `poll(20 ms)` → drain commands → publish events.
- The UI talks to an endpoint through an `EndpointHandle` (`Send + Clone`): a command sender and event subscriptions. Event channels to the UI are bounded; when the UI falls behind, old events are dropped and counted (`Status::Dropped(n)`), so memory does not grow without limit.
- The core does not depend on egui: it calls a `waker: Arc<dyn Fn() + Send + Sync>`, and the application passes one that asks egui to repaint.

## Alternatives considered

### Alternative 1: iced
- **Pros**: retained Elm-style architecture; good for forms.
- **Cons**: high-rate streaming views (terminal, hex dump, traffic counters) mean messages and diffing per update; fewer ready widgets for tables and plots; breaking releases.
- **Why not chosen**: an immediate-mode UI fits views that redraw from live buffers, with less code.

### Alternative 2: Slint or Tauri (web front end)
- **Pros**: designer-friendly markup (Slint); web tooling and styling (Tauri).
- **Cons**: a second language for the UI; for Tauri, a webview and a serialization boundary for every byte of traffic shown.
- **Why not chosen**: CommDeck is a Rust tool whose UI shows raw data at high rates; one language and no IPC boundary is simpler.

### Alternative 3: tokio with `spawn_blocking` / `LocalSet`
- **Pros**: async TCP/UDP scales to many connections; `rumqttc` has an async client.
- **Cons**: both C++ APIs block, so they would sit in `spawn_blocking` or be pinned to a `LocalSet` because of `!Send`, which is the thread model again with a runtime on top; async "colour" spreads into the core and the drivers; stack traces get harder to read.
- **Why not chosen**: tens of threads cost nothing here. Revisit if a TCP server must handle hundreds of clients.

## Consequences

### Positive
- `!Send` C++ objects stay on their thread by construction; no `unsafe impl Send` anywhere (FB-011 is handled, not hidden).
- The ferrobridge backends and the pure Rust backends (`serialport`, `rumqttc`'s synchronous client) fit the same `Driver` trait and run the same conformance tests.
- The core is testable without a UI and without C++ (an in-memory `MockDriver`).

### Negative
- A TCP server uses one thread per client (`max_clients`, default 8).
- Writes wait for the current read budget (up to ~20 ms), acceptable for a terminal and a bridge.
- egui redraws the whole UI each frame; very long logs need ring buffers and virtualised lists (planned: about 100 000 lines per log).

### Risks
- **A C++ crash or hang kills or freezes the endpoint's thread, and a segfault kills the process.** Mitigation: a timeout on every blocking call; panics are caught at `join` and reported as `Event::Error`; an out-of-process driver host if crashes happen in practice.
- **egui breaking changes** between 0.x releases. Mitigation: pinned versions in the workspace; views kept thin so an upgrade touches little code.
