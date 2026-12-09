# Plan: Milestone 5 — TCP/UDP tool

**Source PRD**: `docs/prd/commdeck.prd.md`
**Selected Milestone**: M5 — TCP/UDP tool: the user can start a listener or client with one click and send messages.
**Complexity**: Medium
**Status**: complete (2026-12-09). Approved by the owner on 2026-12-09 (all remaining milestone plans approved together).

## Summary
Three network drivers on the M3 runtime: a TCP server that accepts many clients, a TCP client and a UDP socket. Frames gain an optional peer address, and the runtime reports bind and peer changes as statuses. The app's "TCP/UDP" module starts and stops one of them with one click, lists peers, and reuses the terminal's send box and traffic view, which move into a shared module. Pure Rust (`std::net`); ferrobridge is not involved.

## Patterns to Mirror
| Category | Source | Pattern |
|---|---|---|
| Drivers | `crates/commdeck-serial/src/driver.rs` | `Driver` with a plain-data `Spec`; `poll` blocks at most the budget; errors map to `EndpointError` kinds |
| Runtime tests | `crates/commdeck-core/src/runtime.rs` tests | Spawn, wait for events with deadlines, close and join |
| Views | `crates/commdeck/src/terminal.rs` | State + `ui`; pump events each frame; waker → repaint |
| End to end | `crates/commdeck/tests/terminal.rs` | Drive the UI with `egui_kittest`, check the other end with plain sockets |

## Files to Change
| File | Action | Why |
|---|---|---|
| `crates/commdeck-core/src/frame.rs` | UPDATE | `Frame { data, peer: Option<SocketAddr> }`, `Frame::to(peer, data)` |
| `crates/commdeck-core/src/driver.rs` | UPDATE | `Status::{Bound(addr), PeerConnected(addr), PeerDisconnected(addr)}` |
| `crates/commdeck-core/src/net/{mod,tcp_server,tcp_client,udp}.rs` | CREATE | The three drivers |
| `crates/commdeck/src/traffic.rs` | CREATE | `SendBox`, line endings, `RowIndex`, `TrafficView` moved out of `terminal.rs`, shared by both modules |
| `crates/commdeck/src/log.rs` | UPDATE | Entries carry the peer; the saved log writes it |
| `crates/commdeck/src/net_tool.rs`, `app.rs` | CREATE / UPDATE | The TCP/UDP module |
| `crates/commdeck/tests/net_tool.rs` | CREATE | End to end over loopback |

## Tasks

### T5.1 — Drivers (test first, loopback)
- **Action**: `TcpServerDriver` (`TcpServerSpec { bind }`): non-blocking listener, accepts any number of clients, reads each without blocking, `Bound`/`PeerConnected`/`PeerDisconnected` statuses, `send` to `frame.peer` or to every client when it is `None` (an unknown peer is an error, the server keeps running). `TcpClientDriver` (`TcpClientSpec { remote, connect_timeout }`): connect with a timeout, `Rx` with the peer, the peer closing ends the endpoint with an error of kind `Closed`. `UdpDriver` (`UdpSpec { bind, default_peer }`): `Rx` with the sender, `send` to `frame.peer` or the default peer, an error without either.
- **Validate**: for each mode over loopback: bytes both ways with the right peers; two server clients, a broadcast reaches both, a targeted send reaches one; a client disconnecting is reported; an address in use and a refused connection give `Io` errors; after close the port can be bound again.

### T5.2 — The module
- **Action**: move the send box and the traffic view out of the terminal (no behaviour change, M3 tests unchanged); entries get a peer, shown and saved. "TCP/UDP" module: mode (TCP server, TCP client, UDP), the addresses, Start/Stop, the bound address, peers (server: connected clients; UDP: senders seen) with a target picker ("All clients" for the server), the shared send box, traffic view and "Save log…".
- **Validate**: form validation tests (address parsing); `egui_kittest`: start a server from the UI, connect a plain `TcpStream`, see the peer, send from the UI, read it, write back, see it; stop → the port is free again.

### T5.3 — Docs
- **Action**: README, AGENTS.md, plan results; PRD row.
- **Validate**: CI green on both OSes.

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
| A busy loop in the non-blocking server | Medium | Sleep a few milliseconds when a poll found nothing, bounded by the budget |
| Port reuse after stop fails (TIME_WAIT) | Medium | The test binds the listening port again (allowed: the listener's own socket is closed; `SO_REUSEADDR` is the default for `std` listeners on Unix) |
| Port clashes between parallel tests | Low | Port 0 everywhere; the bound address is reported by a status |

## Acceptance
- [x] T5.1: driver tests pass for all three modes
- [x] T5.2: M3 tests unchanged and green; the module's tests pass; the port is free after stop
- [x] T5.3: CI green; docs updated

## Results (2026-12-09)

**Core** (`commdeck-core`):
- `Frame` gained `peer: Option<SocketAddr>` (`Frame::with_peer`).
- `Status` gained `Bound`, `PeerConnected` and `PeerDisconnected`.
- `commdeck_core::net` holds three drivers on `std::net`. No new dependency.
  - `TcpServerDriver`: a non-blocking listener and clients. It sleeps 5 ms when a poll finds nothing. Sending without a peer goes to every client; an unknown peer gives a `NotFound` error and the server keeps running.
  - `TcpClientDriver`: connects with a timeout; names are resolved on the endpoint thread. If the peer closes, the endpoint ends with an error of kind `Closed`.
  - `UdpDriver`: received datagrams carry their sender. A send goes to the frame's peer, else to the default peer. ICMP "port unreachable" errors are ignored.
- 7 loopback tests cover:
  - many clients, broadcast and targeted sends, disconnects;
  - a port already in use, a refused connection, a bad address;
  - UDP with and without a peer;
  - the port is free after close.
- 5 repeated runs were stable.

**App**:
- The send box, the line endings, the row index and the traffic view (toolbar, virtualised rows, save) moved from `terminal.rs` to `traffic.rs`. The terminal's behaviour and M3's tests are unchanged.
- Log entries carry the peer. The view shows it after the arrow, and the saved log writes it after `RX`/`TX`.
- The "TCP/UDP" module (`net_tool.rs`):
  - mode picker, addresses with inline validation, Start/Stop (Cancel while connecting);
  - a status line: "Listening on … ; n client(s)", "Connected to …" or "Bound to …";
  - a "Send to" picker: all clients or one for the server; the remote address or a sender seen for UDP;
  - the shared send box and traffic view, and "Save log…".

**Tests**:
- Form validation tests.
- `crates/commdeck/tests/net_tool.rs` drives the UI over loopback for all three modes:
  - the server: Start, a client connects and is listed, Send reaches it, its reply is shown with its peer, and after Stop the port can be bound again;
  - the client: the server's greeting is shown, and the server closing ends the session with a message;
  - UDP: a reply to a sender picked from the peers.

**ferrobridge**: not involved in this milestone.
