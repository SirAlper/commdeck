# CommDeck

A desktop communications manager written in Rust with egui: a connections and ports panel, a serial terminal, a TCP/UDP tool and a serial ↔ TCP bridge (MQTT comes in v0.2).

Its main purpose is to try **ferrobridge 0.3 from crates.io** the way an outside user would: C++ communication libraries ([wjwwood/serial](https://github.com/wjwwood/serial), later Eclipse Paho MQTT C++) are bound with ferrobridge, and every point of friction is recorded in `docs/ferrobridge-feedback.md`.

Open source: `MIT OR Apache-2.0`.

Status: **Milestone 0 (measurement) is in progress** (`docs/plans/m0-measurement.md`). There is no application code yet.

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
- **No UI code until ADR-0002 is accepted.**
- Everything in the repo (documents, comments, commit messages) is written in English.
- **No AI attribution anywhere:** no assistant or tool vendor is named in commits (messages, authors, trailers), pull requests, issues or tracked files. Assistant-specific instruction files and settings stay untracked (local excludes in `.git/info/exclude`); this file is the tracked source of the project instructions. A planning command that writes its plan elsewhere: move the plan to `docs/plans/`.

## Layout (planned, see the PRD)
- `vendor/serial/`: wjwwood/serial as a git submodule (MIT). Vendored C++ is never edited.
- `crates/commdeck-core`, `commdeck-serial`, `commdeck-mqtt`, `commdeck-netinfo`, `commdeck`: from M1/M2 on. Generated ferrobridge code lives only inside the binding crates, in a private `mod generated`, and is committed.

## Commands
```bash
export LIBCLANG_PATH="$(brew --prefix llvm)/lib"   # on macOS, Apple's libclang is loaded otherwise
git submodule update --init                         # vendor/serial
ferrobridge doctor                                  # ferrobridge-cli 0.3.0
ferrobridge generate vendor/serial/include/serial/serial.h --out-dir <dir> \
  --include-as serial/serial.h -- -I vendor/serial/include
```
