# CommDeck

A desktop communications manager written in Rust with egui: a connections and ports panel, a serial terminal, a TCP/UDP tool and a serial ↔ TCP bridge (MQTT comes in v0.2).

Its main purpose is to try **ferrobridge 0.3 from crates.io** the way an outside user would: C++ communication libraries ([wjwwood/serial](https://github.com/wjwwood/serial), later Eclipse Paho MQTT C++) are bound with ferrobridge, and every point of friction is recorded in `docs/ferrobridge-feedback.md`.

Open source: `MIT OR Apache-2.0`.

Status: **Milestone 1 (repository skeleton) is in progress** (`docs/plans/m1-skeleton.md`). M0 is complete: ADR-0002 binds both C++ libraries with ferrobridge through small facades. The application opens an empty window.

## Documents
- Requirements (PRD): `docs/prd/commdeck.prd.md`. The planning command `/ecc:plan docs/prd/commdeck.prd.md` reads this file. The owner keeps a Turkish copy in personal notes; when one changes, both are updated together.
- Milestone plans and reports: `docs/plans/`.
- Architecture decisions: `docs/adr/` (written from M0 on; ADR-0002 decides "bind with ferrobridge or fall back to a pure Rust crate").
- ferrobridge friction log: `docs/ferrobridge-feedback.md`.
- Personal notes and local paths stay out of the repo (untracked local files).

## Working rules
- Every milestone: plan with `/ecc:plan` → approval → TDD → review → commit.
- **Priority rule:** when the two goals conflict, the ferrobridge trial comes first. A C++ library that does not bind is first pushed with annotations and a small facade, the result is recorded in numbers, and only then do we fall back to a pure Rust crate (`serialport`, `rumqttc`).
- **Use ferrobridge from outside:** only `ferrobridge = "0.3"` / `ferrobridge-build = "0.3"` from crates.io and `ferrobridge-cli` 0.3.x; never a path dependency on a ferrobridge checkout (it would hide friction). If ferrobridge needs a fix, do not wait: work around it on 0.3 and log it.
- **Log every friction immediately** in `docs/ferrobridge-feedback.md` (an `FB-NNN` id, severity, workaround). Small ones too.
- UI code waited for ADR-0002 (accepted 2026-12-08). Views stay thin: state structs plus a pure `fn ui(&mut self, ui: &mut egui::Ui)`, tested with `egui_kittest` (ADR-0001).
- Everything in the repo (documents, comments, commit messages) is written in English.
- **No AI attribution anywhere:** no assistant or tool vendor is named in commits (messages, authors, trailers), pull requests, issues or tracked files. Assistant-specific instruction files and settings stay untracked (local excludes in `.git/info/exclude`); this file is the tracked source of the project instructions. A planning command that writes its plan elsewhere: move the plan to `docs/plans/`.

## Layout
- `crates/commdeck-core`: the UI-free core (no egui, no C++, no async runtime). Empty until M2.
- `crates/commdeck`: the eframe application (`app.rs` holds the testable view).
- Later: `commdeck-serial` (M2), `commdeck-netinfo` (M4), `commdeck-mqtt` (M6). Generated ferrobridge code lives only inside these binding crates, in a private `mod generated`, and is committed (ADR-0002).
- `vendor/serial/`: wjwwood/serial as a git submodule (MIT); moves under `crates/commdeck-serial/` in M2. Vendored C++ is never edited (ADR-0005).
- `measure/`: the M0 measurement scripts and facades (outside the workspace).
- Lints: workspace-wide (`Cargo.toml`), `unsafe_code = "forbid"` except in binding crates; no `unwrap`/`expect` outside tests. Dependency licenses: `deny.toml`, one exception per crate with a reason (ADR-0005).

## Commands
```bash
cargo run -p commdeck                               # the application
cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check                                    # licenses, advisories, sources
export LIBCLANG_PATH="$(brew --prefix llvm)/lib"   # on macOS, Apple's libclang is loaded otherwise
git submodule update --init                         # vendor/serial
ferrobridge doctor                                  # ferrobridge-cli 0.3.0
ferrobridge generate vendor/serial/include/serial/serial.h --out-dir <dir> \
  --include-as serial/serial.h -- -I vendor/serial/include
```
