# ADR-0006: Read the socket table from /proc and lsof, without a new crate

**Date**: 2026-12-09
**Status**: proposed
**Deciders**: project owner (to accept or change)

## Context

M4 lists the machine's TCP and UDP sockets, listening and connected, with the owning process when the OS shows it, on macOS and Linux. Building CommDeck needs no libclang today: the ferrobridge bindings are committed (ADR-0003). A socket crate that runs bindgen at build time would bring that requirement back for every user. Crates surveyed on 2026-12-09 (crates.io):

| Crate | Version (updated) | Covers | Build needs |
|---|---|---|---|
| `netstat2` | 0.11.2 (2025-08) | All TCP/UDP sockets with PIDs | `bindgen` on macOS and Linux (libclang) |
| `listeners` | 0.6.1 (2026-08) | Listening sockets with PIDs only | Nothing extra |
| `sysinfo` | 0.40.5 (2026-11) | Processes (names), no sockets | Nothing extra; MSRV 1.95 |

## Decision

`commdeck-netinfo` reads the socket table itself, with no new dependency: on Linux from `/proc/net/{tcp,tcp6,udp,udp6}` plus `/proc/<pid>/fd` and `/proc/<pid>/comm` for owners, on macOS from the field output of the system's `lsof` (`lsof -nP -i -F pctPnT -T s`). Both parsers are pure functions tested on recorded output.

## Alternatives considered

### Alternative 1: `netstat2`
- **Pros**: one call for every socket with PIDs; Windows support for later.
- **Cons**: runs `bindgen` at build time on macOS and Linux, so libclang becomes a build requirement again; process names need `sysinfo` too.
- **Why not chosen**: the build requirement.

### Alternative 2: `listeners` (+ `sysinfo`)
- **Pros**: pure Rust, maintained, gives process names.
- **Cons**: listening sockets only; the PRD asks for connections too.
- **Why not chosen**: half of the list would be missing.

### Alternative 3: our own FFI to `libproc` / netlink
- **Pros**: no subprocess on macOS.
- **Cons**: `unsafe` in a crate that otherwise needs none; more code to keep correct.
- **Why not chosen**: `lsof` gives the same data, and parsing text is safe and testable.

## Consequences

### Positive
- No new dependency and no build requirement; no `unsafe`.
- The parsers are tested on fixtures, so CI covers both formats on either OS.

### Negative
- macOS depends on `/usr/sbin/lsof` (shipped with the OS) and a subprocess per snapshot (about 25 ms on the owner's machine).
- Windows will need its own collector (not in v0.1).

### Risks
- Without root, other users' processes are hidden on both systems: their sockets are listed with an unknown process, never as an error.
- `lsof` output could change; field mode is meant for programs, and unknown fields are ignored.
