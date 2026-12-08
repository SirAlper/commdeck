# CommDeck

A desktop communications manager written in Rust with egui: a connections and ports panel, a serial terminal, a TCP/UDP tool and a serial ↔ TCP bridge (MQTT comes in v0.2).

Its main purpose is to try **ferrobridge 0.3 from crates.io** the way an outside user would: C++ communication libraries ([wjwwood/serial](https://github.com/wjwwood/serial), later Eclipse Paho MQTT C++) are bound with ferrobridge, and every point of friction is recorded in `docs/ferrobridge-feedback.md`.

Open source: `MIT OR Apache-2.0`.

Status: **v0.1 is ready to tag; Milestone 6 (MQTT, v0.2) is next** (`docs/plans/`). M0–M5, M7 and M8 are done (T7.3 waits for M6; M8 leaves the `v0.1.0` tag, publishing the draft release and filing the ferrobridge issues to the owner): ADR-0002 binds both C++ libraries with ferrobridge through small facades; the serial terminal works over both serial backends; the connections panel lists sockets and serial ports; the TCP/UDP tool runs a server, client or UDP socket; serial ↔ TCP bridges are saved in profiles (ADR-0004, proposed); releases are built by `.github/workflows/release.yml` from a tag (`docs/releasing.md`).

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
- `crates/commdeck-core`: the UI-free core (no egui, no C++, no async runtime): frames, events, the `Driver` trait and the endpoint runtime (one thread per endpoint, ADR-0001); `net`: TCP server/client and UDP drivers; `bridge`: two endpoints joined on a thread; `profile`: versioned TOML profiles; `testkit` feature: `MockDriver`.
- `crates/commdeck`: the eframe application, a library plus a thin `main.rs`: `app.rs` (module side panel), `bridges.rs`, `connections.rs`, `net_tool.rs`, `serial_form.rs`, `terminal.rs`, `traffic.rs` (shared send box and traffic view), `hex.rs`, `log.rs`; `tests/{terminal,net_tool,bridge}.rs` run end to end (pty pair, loopback). Features `fb` (default) and `serialport` pass through to `commdeck-serial`.
- `crates/commdeck-serial`: serial ports behind one safe API, two backends: `fb` (default; wjwwood/serial bound with ferrobridge) and `serialport` (pure Rust). `vendor/serial/` is the submodule (never edited, ADR-0005), `cpp/` the facade, `ferrobridge.toml` the annotations (each cites `file:line`), `src/generated/` the committed bridge (ADR-0003; never edited, regenerate with `scripts/regen-serial.sh`), `tests/conformance.rs` the tests both backends must pass over a `socat` pty pair.
- `crates/commdeck-netinfo`: the socket snapshot (Linux `/proc`, macOS `lsof`; ADR-0006), pure Rust, no `unsafe`.
- Later: `commdeck-mqtt` (M6). Generated ferrobridge code lives only inside binding crates, in a private `mod generated` (ADR-0002).
- `scripts/`: `regen-serial.sh` (ADR-0003), `package-macos.sh` / `package-linux.sh` (release archives into `dist/`), `notices.sh` (`THIRD_PARTY_NOTICES`: `packaging/notices-vendored.txt` by hand plus `cargo about` with `about.toml`/`about.hbs`). Release steps: `docs/releasing.md`; changes: `CHANGELOG.md`.
- `measure/`: the M0 measurement scripts and facades (outside the workspace).
- Lints: workspace-wide (`Cargo.toml`), `unsafe_code = "forbid"` except in binding crates; no `unwrap`/`expect` outside tests. Dependency licenses: `deny.toml`, one exception per crate with a reason (ADR-0005).

## Commands
```bash
cargo run -p commdeck                               # the application
cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check                                    # licenses, advisories, sources
export LIBCLANG_PATH="$(brew --prefix llvm)/lib"   # on macOS, Apple's libclang is loaded otherwise
cargo test -p commdeck-serial --all-features        # both serial backends (needs socat)
git submodule update --init                         # crates/commdeck-serial/vendor/serial
ferrobridge doctor                                  # ferrobridge-cli 0.3.0
scripts/regen-serial.sh && git diff --exit-code     # the committed bridge is current
measure/serial/measure.sh                           # the M0 coverage numbers
scripts/package-macos.sh                            # dist/CommDeck.app and its zip (needs cargo-about)
```
