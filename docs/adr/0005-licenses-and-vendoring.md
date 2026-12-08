# ADR-0005: Licenses and vendored C++ sources

**Date**: 2026-12-08
**Status**: accepted (2026-12-08)
**Deciders**: Alper (project owner)

## Context

CommDeck is open source and will be distributed as binaries for macOS and Linux, and possibly on crates.io (an open question of the PRD, decided in M8). Its binaries contain Rust crates from crates.io and, after ADR-0002, C++ code compiled from two libraries:
- **wjwwood/serial**: MIT (`crates/commdeck-serial/vendor/serial/LICENSE`), used from M2.
- **Eclipse Paho MQTT C and C++**: dual licensed, EPL-2.0 or EDL-1.0 (`LICENSE`, `edl-v10`, `epl-v20` in the Paho repositories), used from M6. EDL-1.0 is the BSD-3-Clause license.

`cargo deny` checks only Cargo dependencies; it does not see vendored C++. The egui stack brings a few licenses beyond MIT/Apache-2.0 (M1 `cargo deny` run: bundled fonts under OFL-1.1 and the Ubuntu Font Licence, BSD-2/3-Clause, BSL-1.0 for Windows-only crates).

## Decision

1. **CommDeck's license**: `MIT OR Apache-2.0`, like ferrobridge and the Rust ecosystem.
2. **Vendoring**: C++ libraries are git submodules under the binding crate (`vendor/`), pinned to a commit, **never edited**. Anything CommDeck needs to change goes in its own facade (`cpp/`, ADR-0002). Upstream bugs found are reported upstream.
3. **Paho is taken under EDL-1.0** (BSD-3-Clause): permissive and compatible with `MIT OR Apache-2.0`; it needs its notice in the binary's documentation. EPL-2.0 is not chosen, since its file-level copyleft would add obligations for no benefit.
4. **Dependency policy**: `deny.toml` allows only permissive licenses compatible with both MIT and Apache-2.0. Anything else is an exception **for one crate**, with its reason in a comment; no license is allowed globally because one crate needs it. M1's exceptions: `epaint_default_fonts` (OFL-1.1, Ubuntu-font-1.0), `tiny-skia` and `tiny-skia-path` (BSD-3-Clause), `arrayref` (BSD-2-Clause), `clipboard-win` and `error-code` (BSL-1.0). Added in M2, accepted by the owner with the M2 plan: `serialport` (MPL-2.0, file-level copyleft; used unmodified from crates.io, so CommDeck's own files carry no obligation).
5. **Notices**: every release carries `THIRD_PARTY_NOTICES` (written in M8): generated for Rust crates (`cargo about` or equivalent) plus a hand-kept section for the vendored C++ and the bundled fonts, since no tool sees them.

## Alternatives considered

### Alternative 1: GPL-family license for CommDeck
- **Pros**: derivatives stay open.
- **Cons**: unlike ferrobridge and most of the Rust ecosystem; makes reusing `commdeck-core` in other tools harder.
- **Why not chosen**: the project's purpose is a reusable example and findings for ferrobridge.

### Alternative 2: copy C++ sources into the repository instead of submodules
- **Pros**: `cargo package` includes them without extra steps; no submodule init.
- **Cons**: local edits become easy and invisible; updating upstream is a manual diff.
- **Why not chosen**: a pinned submodule makes "never edited" checkable. Publishing to crates.io may still copy the sources into the package at release time; that is M8's decision.

### Alternative 3: allow OFL-1.1, BSD and BSL globally in `deny.toml`
- **Pros**: shorter configuration.
- **Cons**: a new dependency under one of these licenses would pass unnoticed.
- **Why not chosen**: per-crate exceptions keep every non-default license a visible decision.

## Consequences

### Positive
- Every license in a release is accounted for: Rust crates by `cargo deny` in CI, vendored C++ and fonts by hand in one file.
- Upstream code stays pristine; facades are the only C++ CommDeck owns.

### Negative
- `THIRD_PARTY_NOTICES` has a hand-kept part that can drift; M8 adds a release checklist item.
- Submodules need `git submodule update --init` before building the binding crates (documented in the README and done in CI from M2).

### Risks
- **A dependency update brings a new license**: `cargo deny` fails in CI; the change needs a new exception with a reason, or a different dependency.
- **crates.io packaging of vendored C++** (size limits, submodules not followed by `cargo package`): decided in M8, possibly with downloadable binaries only.
