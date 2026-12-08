# Plan: Milestone 1 — Repository skeleton

**Source PRD**: `docs/prd/commdeck.prd.md`
**Selected Milestone**: M1 — Repository skeleton: an empty application builds on macOS and Linux; CI is green.
**Complexity**: Small
**Status**: complete (2026-12-08). Plan approved by the owner on 2026-12-08; CI green on the first run.

## Summary
Turn the repository into a Cargo workspace with two crates, `commdeck-core` (no UI, no C++; empty for now) and `commdeck` (the eframe application, which opens one empty window), with the lints, license checks and CI that every later milestone builds on. Record the two decisions the architecture assigns to M1: ADR-0001 (egui/eframe, thread-confined drivers, no tokio) and ADR-0005 (licenses and vendoring). No binding crate yet: `commdeck-serial` comes in M2, `commdeck-netinfo` in M4, `commdeck-mqtt` in M6, each when its first code exists.

M1 has no ferrobridge work. Still recorded for ferrobridge: nothing, unless a ferrobridge crate shows up in `cargo deny` (it should not; no crate depends on it yet).

## Patterns to Mirror
| Category | Source | Pattern |
|---|---|---|
| Workspace lints | ferrobridge `Cargo.toml` (`[workspace.lints]`) | `missing_docs = "warn"`, `unsafe_op_in_unsafe_fn = "deny"`; clippy `all` warn, `unwrap_used`/`expect_used`/`undocumented_unsafe_blocks` deny; each crate has `[lints] workspace = true`. CommDeck adds `unsafe_code = "forbid"` (architecture §1: only binding crates may use `unsafe`, and they opt out per crate in M2) |
| Clippy config | ferrobridge `clippy.toml` | `allow-unwrap-in-tests`, `allow-expect-in-tests` |
| Dependency policy | ferrobridge `deny.toml` | Advisories fail unless listed with a reason; a license allow-list compatible with `MIT OR Apache-2.0`; `wildcards = "deny"`; each exception has a comment |
| CI | ferrobridge `.github/workflows/ci.yml` | `ubuntu-24.04` + `macos-15` matrix, `fail-fast: false`, `dtolnay/rust-toolchain@stable`, `Swatinem/rust-cache@v2`; fmt, clippy `-D warnings`, test, `cargo doc` with `RUSTDOCFLAGS=-D warnings`; a separate MSRV job; `permissions: contents: read` |
| ADRs | `docs/adr/template.md`, `docs/adr/0002-…` | Context with numbers, Decision, Alternatives (Pros/Cons/Why not chosen), Consequences; index row in `docs/adr/README.md` |
| Errors | architecture §6 | Libraries: `thiserror`; `anyhow` only in `main`. M1 has no fallible library code, so neither is added yet; `main` returns `eframe::Result` |
| Logging | architecture §6 | `tracing` comes with the first thing worth logging (M3); not added in M1 |
| Tests | — | No Rust code exists yet. M1 sets the pattern: unit tests in the crate (`#[cfg(test)] mod tests`), UI tests with `egui_kittest` against a pure `fn ui(&mut self, ui: &mut egui::Ui)` (architecture §7: views are thin) |

## Files to Change
| File | Action | Why |
|---|---|---|
| `Cargo.toml` | CREATE | Workspace (`resolver = "3"`, edition 2024, `rust-version`, `license = "MIT OR Apache-2.0"`, shared dependency versions, lints) |
| `clippy.toml`, `deny.toml`, `rustfmt.toml` (only if a non-default setting is needed) | CREATE | Lint and dependency policy |
| `crates/commdeck-core/{Cargo.toml,src/lib.rs}` | CREATE | The UI-free core; a crate doc stating its rules (no egui, no C++, no tokio) |
| `crates/commdeck/{Cargo.toml,src/main.rs,src/app.rs}` | CREATE | eframe application: window title "CommDeck", an empty central panel with the product name and version; `app.rs` holds the testable `ui` function |
| `README.md` | CREATE | What CommDeck is, status, build instructions (macOS, Linux system packages), links to the PRD, ADRs and the feedback log |
| `docs/adr/0001-egui-and-thread-confined-drivers.md` | CREATE | egui/eframe; one OS thread per endpoint; `crossbeam-channel`; no tokio (architecture §2–§3) |
| `docs/adr/0005-licenses-and-vendoring.md` | CREATE | `MIT OR Apache-2.0`; wjwwood/serial (MIT) as a submodule; Paho taken under EDL-1.0 (BSD-3-Clause); `THIRD_PARTY_NOTICES` kept by hand for vendored C++; `deny.toml` exceptions |
| `docs/adr/README.md` | UPDATE | Index rows for 0001 and 0005 |
| `docs/ferrobridge-issue-template.md` | CREATE | The template for filing a finding upstream in M8: FB id, ferrobridge version, minimal header, command, expected/actual output, workaround |
| `.github/workflows/ci.yml` | CREATE | CI on Linux and macOS |
| `AGENTS.md` | UPDATE | Status line (M1), the real layout, commands (`cargo run -p commdeck`) |
| `docs/prd/commdeck.prd.md` (+ the owner's Turkish copy) | UPDATE | M1 row `in-progress` → `complete` |

## Tasks

### T1.1 — Workspace, lints and the empty application (TDD) · done 2026-12-08
- **Action**:
  1. Root `Cargo.toml` with `members = ["crates/*"]`; `measure/` and `vendor/` stay outside the workspace. Dependency versions checked on 2026-12-08: `eframe` 0.38.0, `egui` 0.38.0, `egui_kittest` 0.38.0. `rust-version` = the highest MSRV among direct dependencies (read from their `Cargo.toml` while writing it).
  2. Test first, in `crates/commdeck/src/app.rs`: an `egui_kittest::Harness` renders `CommDeckApp::ui` and finds a label "CommDeck" and the version from `CARGO_PKG_VERSION`. Watch it fail, then write the app.
  3. `main.rs`: `eframe::run_native("CommDeck", NativeOptions { viewport: … with_title("CommDeck").with_min_inner_size(…) })`. No other UI.
  4. `commdeck-core/src/lib.rs`: the crate doc only, plus `#![forbid(unsafe_code)]` through the workspace lint. It gets content in M2/M3.
- **Result**: the `egui_kittest` test failed first (no label), then passed with the view; it runs without a GPU (no `snapshot` feature). fmt, clippy `-D warnings`, test and doc are clean; `cargo +1.95 check` passes (MSRV). The binary starts and runs without errors on macOS. One deprecation met on the way: `CentralPanel::show_inside` is renamed `show` in egui 0.38.
- **Mirror**: ferrobridge workspace lints and `clippy.toml`.
- **Validate**:
  ```bash
  cargo fmt --all --check
  cargo clippy --workspace --all-targets -- -D warnings
  cargo test --workspace
  RUSTDOCFLAGS=-D warnings cargo doc --workspace --no-deps
  cargo run -p commdeck      # a window titled "CommDeck" opens (manual check, macOS)
  ```

### T1.2 — Dependency policy (`cargo deny`) · done 2026-12-08
- **Action**: `deny.toml` after ferrobridge's. The egui tree is expected to need license exceptions (for example the bundled fonts in `epaint_default_fonts`: `OFL-1.1`, `Ubuntu-font-1.0`); each one is allowed per crate with a comment, not globally. Any duplicate-version warning is left as a warning.
- **Result**: six crates needed a license outside the allow-list, each now allowed for that crate only: `epaint_default_fonts` (OFL-1.1, Ubuntu-font-1.0), `tiny-skia` and `tiny-skia-path` (BSD-3-Clause; Wayland window decorations), `arrayref` (BSD-2-Clause), `clipboard-win` and `error-code` (BSL-1.0; Windows only). 22 duplicate-version warnings from the winit/objc2/windows-sys tree are left as warnings. No advisories.
- **Validate**: `cargo deny check` passes locally (`cargo-deny` 0.22.2 is installed). ✓

### T1.3 — ADR-0001 and ADR-0005 · done 2026-12-08 (accepted by the owner)
- **Action**: write both in the ADR format, status `proposed`, and ask the owner to accept them with the plan's completion. Both accepted on 2026-12-08. ADR-0001 records: egui/eframe (immediate mode, one crate for macOS and Linux, `egui_kittest` for tests) against iced, Slint and Tauri; plain OS threads + `crossbeam-channel` against tokio (`!Send` wrappers, FB-011); the `Driver` trait shape and bounded UI channels from architecture §2. ADR-0005 records the license of each vendored library, how it is taken (submodule, never edited), the `THIRD_PARTY_NOTICES` duty and the `deny.toml` exceptions from T1.2.
- **Validate**: both linked from `docs/adr/README.md`; owner accepts.

### T1.4 — README, issue template, AGENTS.md · done 2026-12-08
- **Action**: `README.md` (status: pre-release; build: Rust stable, on Linux the eframe system packages from the CI job; links). `docs/ferrobridge-issue-template.md`. `AGENTS.md`: status M1, the real layout, `cargo run -p commdeck`.
- **Validate**: every link in `README.md` resolves to a tracked file (`grep -o '](\([^)]*\))'` check); no assistant or tool vendor is named in tracked files (AGENTS.md).

### T1.5 — CI · done 2026-12-08
- **Action**: `.github/workflows/ci.yml`:
  - `check` matrix `ubuntu-24.04`, `macos-15`: fmt, clippy `-D warnings`, test, doc. Linux installs the eframe build packages (`libxkbcommon-dev`, `libwayland-dev`, `libxcb-render0-dev`, `libxcb-shape0-dev`, `libxcb-xfixes0-dev`, `libgl1-mesa-dev` — confirmed against eframe 0.38's README while writing the job).
  - `deny`: `EmbarkStudios/cargo-deny-action`.
  - `msrv`: `cargo check --workspace --all-targets` on the declared `rust-version`.
  - No submodule checkout and no `socat`/`mosquitto` yet: nothing in M1 uses them. M2 adds the submodule, `socat` and the regeneration check; M6 adds `mosquitto`.
- **Needs the owner**: the GitHub repository `SirAlper/commdeck` does not exist yet, and nothing has been pushed. Creating it (public or private) and the first push are the owner's decision; the plan stops before them and asks.
- **Result so far**: the workflow parses (YAML), and every command in it passes locally on macOS, including the MSRV check on Rust 1.95. The Linux job is untested until the first push.
- **Result**: the public repository `SirAlper/commdeck` was created by the owner's decision; on pull request #1 all four jobs passed on the first run (`check` on `ubuntu-24.04` and `macos-15`, `msrv` in 1 min 37 s, `cargo deny` in 39 s).
- **Validate**: CI green on both operating systems for the M1 commit. ✓

## Validation
```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
RUSTDOCFLAGS=-D warnings cargo doc --workspace --no-deps
cargo deny check
gh run list --limit 1                     # CI green (after the owner's push)
```

## Risks
| Risk | Likelihood | Mitigation |
|---|---|---|
| eframe on the Linux runner needs system packages the job lacks | Medium | Install the list from eframe's README; the job fails at build time, not silently |
| `egui_kittest` needs a GPU renderer | Low | Use it without the snapshot feature (AccessKit queries only); if it still needs one, test `ui` through a headless `egui::Context::run` instead |
| `cargo deny` fails on font or Unicode licenses in the egui tree | High | Per-crate exceptions with reasons, recorded in ADR-0005 |
| The MSRV of eframe 0.38 is newer than expected | Low | Declare what the dependencies need; the MSRV job keeps it honest |
| macOS runner image changes (`macos-15`) | Low | Pinned image name as in ferrobridge |
| CI cannot run before the owner creates the GitHub repository | Certain | Local validation first; ask before creating or pushing |

## Acceptance
- [x] T1.1: workspace builds; the window opens; the `egui_kittest` test passes; clippy and docs are clean
- [x] T1.2: `cargo deny check` passes, every exception has a reason
- [x] T1.3: ADR-0001 and ADR-0005 written and accepted by the owner
- [x] T1.4: README, issue template, AGENTS.md updated; no assistant name in tracked files
- [x] T1.5: CI green on `ubuntu-24.04` and `macos-15`
