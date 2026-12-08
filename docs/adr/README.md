# Architecture Decision Records

The record of architecture decisions. For a new ADR, copy `template.md` and increment the number. The numbers follow the architecture plan: 0003 (committed bindings and the regeneration check) comes in M2, 0004 (profile schema, safe default bind address) in M7.

| ADR | Title | Status | Date |
|-----|-------|--------|------|
| [0001](0001-egui-and-thread-confined-drivers.md) | egui/eframe for the UI; drivers confined to their own OS threads, no async runtime | proposed | 2026-12-08 |
| [0002](0002-c++-bindings-or-rust-crates.md) | Bind the C++ libraries with ferrobridge through small facades | accepted | 2026-12-08 |
| [0005](0005-licenses-and-vendoring.md) | Licenses and vendored C++ sources | proposed | 2026-12-08 |
