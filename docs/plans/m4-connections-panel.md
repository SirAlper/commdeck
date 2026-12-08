# Plan: Milestone 4 — Connections panel

**Source PRD**: `docs/prd/commdeck.prd.md`
**Selected Milestone**: M4 — Connections panel: the user sees local connections, ports and serial ports in one list.
**Complexity**: Medium
**Status**: complete (2026-12-09). Approved by the owner on 2026-12-09 (all remaining milestone plans approved together).

## Summary
A new UI-free crate, `commdeck-netinfo`, takes a snapshot of the machine's TCP and UDP sockets with the owning process where the OS shows it. The app gets a "Connections" module: a table with filters (TCP/UDP, listening only, text search), manual refresh or refresh every N seconds, and a serial port section from M2's `list_ports`. The snapshot runs on its own thread (ADR-0001: "one for the connections snapshot"). This milestone is pure Rust: ferrobridge is not involved.

## Patterns to Mirror
| Category | Source | Pattern |
|---|---|---|
| Crate shape | `crates/commdeck-serial/src/{lib,error}.rs` | Small public API, `thiserror` error with kind + message |
| Views | `crates/commdeck/src/terminal.rs` | State struct + `fn ui(&mut self, ui)`; pure helpers tested without egui; `egui_kittest` queries by label |
| Threads | `crates/commdeck/src/terminal.rs`, ADR-0001 | Work off the UI thread; the UI drains a channel each frame; a waker requests a repaint; nothing outlives the app |
| Tests | `crates/commdeck/tests/terminal.rs` | Real resources (a listener the test opens), deadlines instead of sleeps |

## Files to Change
| File | Action | Why |
|---|---|---|
| `crates/commdeck-netinfo/` | CREATE | `Socket`, `Protocol`, `TcpState`, `sockets()`; Linux `/proc` and macOS `lsof` collectors; parsers tested on fixtures |
| `crates/commdeck/src/connections.rs` | CREATE | Filter, sort, refresh scheduling, the table and the serial port section |
| `crates/commdeck/src/app.rs` | UPDATE | Enable the Connections module |
| `docs/adr/0006-socket-snapshot-without-new-dependencies.md` | CREATE | The collection decision (proposed, for the owner) |
| `Cargo.toml`, `AGENTS.md`, `README.md`, PRD | UPDATE | Workspace member, layout, status |

## Tasks

### T4.1 — Socket snapshot (`commdeck-netinfo`), ADR-0006
- **Action**: survey the crates (`netstat2`, `listeners`, `sysinfo`), record the choice in ADR-0006. Public API: `Socket { protocol, local: SocketAddr, remote: Option<SocketAddr>, state: Option<TcpState>, pid: Option<u32>, process: Option<String> }`, `sockets() -> Result<Vec<Socket>, NetinfoError>`. Linux: parse `/proc/net/{tcp,tcp6,udp,udp6}`, map socket inodes to processes through `/proc/<pid>/fd` and `/proc/<pid>/comm` (processes that cannot be read stay `None`). macOS: run `lsof -nP -i -F pctPnT -T s` and parse its field output.
- **Validate**: parser tests on recorded output (IPv4, IPv6, wildcard, scope ids, UDP without a peer, every TCP state); an integration test opens a `TcpListener` and an established pair and finds them in `sockets()` with the test's PID.

### T4.2 — The table and its filters
- **Action**: `ConnectionsView`: filters (TCP, UDP, listening only, a search over address, port, process and PID), sort by protocol then local port; refresh on demand, or every N seconds (1, 2, 5, 10); the snapshot runs on a worker thread, its result comes back through a channel with a waker; "unknown" for a process the OS does not show.
- **Validate**: unit tests of the filter and sort logic; an `egui_kittest` test with a fixed snapshot (rows shown, the filter hides rows, "unknown" shown).

### T4.3 — Serial ports section
- **Action**: the same view lists serial ports from `commdeck_serial::list_ports()` (path, description, hardware id), refreshed with the sockets; an "Open in terminal" button fills the serial form and switches module.
- **Validate**: a test that "Open in terminal" switches module with the path set; whether a `socat` pty appears is recorded (wjwwood/serial lists IOKit devices on macOS and `/dev/tty*` patterns on Linux).

### T4.4 — Docs, CI
- **Action**: README and AGENTS.md; plan results; ADR-0006 listed for the owner. No new system packages expected (`lsof` ships with macOS).
- **Validate**: CI green on both OSes; `cargo deny check` passes.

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
| Other users' processes are hidden without root (macOS `lsof`, Linux `/proc/<pid>/fd`) | High | Show "unknown"; never an error |
| `lsof` output differs between macOS versions | Low | Field mode (`-F`) is stable; unknown fields are ignored; fixtures from this machine |
| `/proc` parsing is wrong for IPv6 byte order | Medium | Fixture tests with known addresses; the integration test opens `[::1]` too |
| A slow snapshot blocks the UI | Low | Worker thread; at most one snapshot in flight |

## Acceptance
- [x] T4.1: parser tests and the live socket test pass on macOS and Linux; ADR-0006 written (proposed)
- [x] T4.2: filter/sort tests and the view test pass
- [x] T4.3: serial section shown; "Open in terminal" works
- [x] T4.4: CI green; docs updated

## Results (2026-12-09)

- **`commdeck-netinfo`** (no new dependency, no `unsafe`; ADR-0006, *proposed*, for the owner): `Socket`, `Protocol`, `TcpState`, `sockets()`. macOS runs `lsof -nP +c 0 -i -F pctPnT -T s` (about 25 ms here; `+c 0` keeps full command names); Linux reads `/proc/net/{tcp,tcp6,udp,udp6}` and maps inodes to processes through `/proc/<pid>/fd`. Duplicates (one socket on several descriptors) are removed. 11 parser tests on recorded output (both formats run on either OS) and a live test that opens a TCP listener, an established pair, a UDP socket and an IPv6 listener and finds each with this process's PID.
- **Connections module** (`crates/commdeck/src/connections.rs`), enabled in the side panel:
  - filters for TCP, UDP and listening only, and a search over address, port, state, process and PID;
  - sorted by protocol, then port;
  - manual refresh, or automatic every 1, 2, 5 or 10 s;
  - the snapshot runs on a worker thread, at most one at a time, and is joined when the view is dropped;
  - a process the OS hides shows as "unknown".
  - Tests: filter, sort and address-text tests, and `egui_kittest` tests on a fixed snapshot (rows shown, "unknown", the filter hides rows).
- **Serial ports section**: from `commdeck_serial::list_ports()`, refreshed with the sockets; "Open … in terminal" fills the serial form and switches module (disabled while the terminal has a port open). A `socat` pty is **not** listed: wjwwood/serial lists IOKit serial services on macOS and only `/dev/ttyACM*`, `ttyS*`, `ttyUSB*`, `tty.*`, `cu.*`, `rfcomm*` on Linux, so ptys are typed into the path field (as in M3).
- **ferrobridge**: not involved in this milestone; nothing to log.
