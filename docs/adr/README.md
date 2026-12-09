# Architecture Decision Records

The record of architecture decisions. For a new ADR, copy `template.md` and increment the number. The numbers follow the architecture plan: 0004 (profile schema, safe default bind address) comes in M7.

| ADR | Title | Status | Date |
|-----|-------|--------|------|
| [0001](0001-egui-and-thread-confined-drivers.md) | egui/eframe for the UI; drivers confined to their own OS threads, no async runtime | accepted | 2026-12-08 |
| [0002](0002-c++-bindings-or-rust-crates.md) | Bind the C++ libraries with ferrobridge through small facades | accepted | 2026-12-08 |
| [0003](0003-committed-bindings-and-regeneration-check.md) | Commit the generated bindings and check them in CI | accepted | 2026-12-09 |
| [0004](0004-profiles-and-safe-bind-address.md) | Profiles as versioned TOML, unknown fields refused, loopback bind by default | proposed | 2026-12-09 |
| [0005](0005-licenses-and-vendoring.md) | Licenses and vendored C++ sources | accepted | 2026-12-08 |
| [0006](0006-socket-snapshot-without-new-dependencies.md) | Read the socket table from /proc and lsof, without a new crate | proposed | 2026-12-09 |
| [0007](0007-mqtt-in-frames-and-bridges.md) | MQTT in frames, controls and bridge profiles | proposed | 2026-12-09 |
