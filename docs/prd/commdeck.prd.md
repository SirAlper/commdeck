# CommDeck

> Product requirements: the *what* and the *why*. The *how* lives in the milestone plans under `docs/plans/` (created by `/ecc:plan docs/prd/commdeck.prd.md`) and in the ADRs under `docs/adr/`. The project owner keeps a Turkish copy of this PRD in personal notes; when one changes, both are updated together.

## Problem
An embedded/IoT developer with serial devices (Arduino boards, USB-serial adapters), network services and an MQTT broker on the desk uses a separate tool for each job:
- a serial terminal (CoolTerm, `screen`/`minicom`),
- a bridge (`ser2net`, `socat`),
- an MQTT client (MQTT Explorer),
- a connection and port list (`lsof`, `netstat`).

Exposing a device on the network or connecting it to MQTT means combining these tools by hand on the command line, and rewriting the setup every time. The cost: lost time, setups that cannot be repeated, and no single place that shows what is connected to what.

**Second problem (the owner's):** ferrobridge 0.3 is released, but it has not been used from crates.io by any outside project against a real C++ library. There is no real usage data to decide which gap the next ferrobridge milestone (M15) should close.

## Evidence
- **Observation (the owner's own experience):** this fragmentation was experienced first-hand with serial devices, `ser2net`/`socat` and MQTT tools.
- **For other embedded/IoT developers:** *Assumption — needs validation via* the v0.1 announcement and the feedback it gets.
- **ferrobridge side:** 0.3 has no outside use yet (only the in-repo demos: PX4 and `AP_Math`). Feedback on its announcements is pending.

## Users
- **Primary:** an embedded/IoT developer with serial devices and network/MQTT services on the desk. The need arises when they want to watch a device, expose it on the network, or connect it to another endpoint. The owner belongs to this group.
- **Secondary (internal):** the ferrobridge owner, who uses CommDeck as a source of findings for ferrobridge.
- **Not for:** network security or penetration testers (no remote scanning), network traffic analysts (no packet capture), people who need field protocol decoding (Modbus, NMEA, MAVLink).

## Priority rule (when the two goals conflict)
**The ferrobridge trial comes first.** If a C++ library cannot be bound with ferrobridge, it is first pushed with annotations and a small facade, and the result is recorded in numbers; only then does CommDeck fall back to a pure-Rust alternative. A blocker is a finding either way. The tool is still completed with the fallback: the goal is to collect findings, not to leave a half-finished application.

## Hypothesis
**For ferrobridge:** we believe that binding C++ communication libraries with ferrobridge 0.3 from crates.io, the way an outside user would, will reveal **in numbers** the gaps that belong in M15. We'll know we're right when, at the end of M0, the coverage of both libraries has been measured, and when, before v0.1, every blocking finding has become a ferrobridge issue with a minimal example header.

**For the tool:** we believe that a desktop application that brings serial ports, TCP/UDP and the connection list into one window, and connects endpoints with **saved bridges**, will make exposing a device on the network repeatable for embedded/IoT developers. We'll know we're right when a serial ↔ TCP bridge is set up from a saved profile with one click and runs with a real device for one hour without interruption.

## Success Metrics
| Metric | Target | How measured |
|---|---|---|
| Measured coverage for both libraries (raw / annotated / with facade) | Exists at the end of M0 | M0 report |
| Share of blocking findings filed as ferrobridge issues | 100%, before v0.1 | `docs/ferrobridge-feedback.md` |
| Lines of facade C++ | Measured; the goal is for it to shrink with later ferrobridge versions | Line count of the facade files, per milestone |
| Time to the first working binding | Measured (a baseline, no target) | Milestone implementation notes |
| Bridge setup from a profile | One click | Manual check, v0.1 acceptance test |
| Bridge stability | One hour with a real device, no data loss, no disconnects | Manual check plus sent/received byte counters |
| The owner's own use in daily work | TBD — needs validation via a two-week usage log after v0.1 | Usage log |

## Scope
**MVP (v0.1), the core without MQTT:**
- Serial terminal (open, configure, send and receive text or hex, timestamped log).
- TCP/UDP test tool (listener and client).
- Connections and ports list (local machine).
- Serial ↔ TCP bridge, saved as a profile and reopened.
- The ferrobridge feedback log.
- macOS and Linux.

The M0 measurement also covers the MQTT library (for the findings), but the MQTT feature is not part of v0.1.

**Out of scope**
- **Scanning remote hosts** — local machine and own network only; CommDeck is not a scanning tool.
- **Windows in v0.1** — macOS and Linux first; Windows in a later release.
- **Protocol decoders** (Modbus, NMEA, MAVLink) — raw bytes and text are enough.
- **Packet capture** — only the traffic of CommDeck's own endpoints is shown; that is Wireshark's job.
- **MQTT and the MQTT ↔ serial bridge in v0.1** — deferred to v0.2.

## Delivery Milestones
<!-- Business outcomes, not engineering tasks. /ecc:plan turns each into a plan. -->
<!-- Status: pending | in-progress | complete -->
<!-- Order: M0 → M1 → M2 → M3 → M4/M5 → M7 → M8 (v0.1) → M6 (v0.2). M6 keeps its number from the original plan. -->

| # | Milestone | Outcome | Status | Plan |
|---|---|---|---|---|
| M0 | Measurement | The ferrobridge coverage of the serial and MQTT libraries is known in numbers; a bind-or-fall-back decision is made for each | complete | [`docs/plans/m0-measurement.md`](../plans/m0-measurement.md) |
| M1 | Repository skeleton | An empty application builds on macOS and Linux; CI is green | complete | [`docs/plans/m1-skeleton.md`](../plans/m1-skeleton.md) |
| M2 | Serial binding | A safe Rust serial API round-trips bytes on a virtual port pair | complete | [`docs/plans/m2-serial-binding.md`](../plans/m2-serial-binding.md) |
| M3 | Serial terminal | The user can talk to a serial device from a window | complete | [`docs/plans/m3-serial-terminal.md`](../plans/m3-serial-terminal.md) |
| M4 | Connections panel | The user sees local connections, ports and serial ports in one list | complete | [`docs/plans/m4-connections-panel.md`](../plans/m4-connections-panel.md) |
| M5 | TCP/UDP tool | The user can start a listener or client with one click and send messages | complete | [`docs/plans/m5-tcp-udp-tool.md`](../plans/m5-tcp-udp-tool.md) |
| M7 | Serial ↔ TCP bridge and profiles | The user can save a bridge that exposes a device on the network and set it up again with one click (without the MQTT ↔ serial bridge) | complete | [`docs/plans/m7-bridges-profiles.md`](../plans/m7-bridges-profiles.md) |
| M8 | v0.1 release | A downloadable release for macOS and Linux; the ferrobridge findings are filed as issues | in-progress | `docs/plans/m8-packaging.md` |
| M6 | MQTT (v0.2) | The user can connect to a broker, subscribe and publish; the MQTT ↔ serial bridge | complete | [`docs/plans/m6-mqtt.md`](../plans/m6-mqtt.md) |

## Open Questions
- [x] M0 result: is the serial library bound with ferrobridge or through the pure-Rust fallback? (This decides the ferrobridge value of the MVP.) **Answered (ADR-0002, 2026-12-08):** bound with ferrobridge through an 8-item facade; `serialport` stays as an alternative backend.
- [x] For MQTT in v0.2: a C++ library or pure Rust? (Depends on the MQTT measurement in M0.) **Answered (ADR-0002, 2026-12-08):** Paho MQTT C++ through a 12-item `Session` facade; `rumqttc` stays as an alternative backend and becomes the default if Paho's build proves impractical in M6.
- [ ] Distribution: downloadable binaries only, or also crates.io (`cargo install commdeck`)? Vendored C++ sources may make crates.io harder. (ADR-0002 keeps C++ for both libraries, so this stays open for M8.) **M8 (2026-12-09):** v0.1 ships downloadable archives only; crates.io stays open for the owner (`docs/releasing.md`, "Not done here").
- [ ] Policy for exposing a bridge on the network: the default is `127.0.0.1` only; how does the user confirm exposing it beyond that?
- [ ] When does Windows come? (After v0.1, depending on user demand.)
- [ ] Do other embedded/IoT developers want this tool? (To be validated with the v0.1 announcement.)

## Risks
| Risk | Likelihood | Impact | Mitigation |
|---|---|---|---|
| ferrobridge cannot bind the serial library's I/O functions (`size_t`) | High | Medium | Push with a facade and record the numbers; fall back afterwards, per the priority rule |
| A ferrobridge fix is needed and CommDeck waits for it | Medium | Medium | Do not wait: continue on 0.3 with a workaround and record the finding |
| The tool is left half-finished once the ferrobridge trial is over | Medium | Medium | The MVP is kept small (MQTT in v0.2); every milestone gives the user a visible result |
| A bridge exposes a device on the network unintentionally | Low | High | Local address by default; exposing it needs explicit confirmation and shows a warning |
| The serial library is barely maintained and may not build on current systems | Medium | Medium | Record it as a finding; fallback backend |
| No interest from other users | Medium | Low | The primary value is the owner's own use and the ferrobridge findings |

---
*Status: M0–M7 complete (2026-12-09; M6 is v0.2, ADR-0007 proposed); M8 done on the repository side (archives, release workflow, notices, ferrobridge issue drafts) and waits for the owner to tag, publish and file the issues. Every milestone in the table is planned; new work starts with a PRD change and `/ecc:plan docs/prd/commdeck.prd.md`.*
