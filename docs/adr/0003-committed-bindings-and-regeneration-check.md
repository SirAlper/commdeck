# ADR-0003: Commit the generated bindings and check them in CI

**Date**: 2026-12-09
**Status**: accepted (2026-12-09)
**Deciders**: Alper (project owner)

## Context

ferrobridge can generate a bridge in two ways: at build time from `build.rs` (`ferrobridge-build` with its `generate` feature, which needs libclang on every machine that builds), or once with `ferrobridge generate`, committing `bridge.rs`, `shim.h` and `shim.cc` and compiling them with `Build::committed` (ferrobridge's own ADR-0004 recommends this for libraries). ADR-0002 keeps generated code inside the binding crates. CommDeck's users build with `cargo install` or download binaries, and its CI should not need LLVM for every job. Generated code can drift: someone edits it by hand, the annotations or the facade change without a regeneration, or a different CLI version or libclang produces different output.

In M2, the bridge of `serial.h` + `cpp/serial_ext.h` is 1 823 lines (`bridge.rs` 1 612, `shim.h` 91, `shim.cc` 120). Regenerating it on macOS with Homebrew libclang 23 and with Apple's libclang 21 gives identical files, and regenerating twice gives identical files.

## Decision

1. Each binding crate commits its generated bridge in `src/generated/` and builds it with `Build::committed`. Building CommDeck needs a C++17 compiler, never libclang.
2. The exact generation command lives in one script per binding (`scripts/regen-serial.sh`; MQTT in M6). Nobody edits generated files: every change goes through the annotations (`ferrobridge.toml`), the facade (`cpp/`) or the vendored version, followed by the script.
3. The CLI's version is pinned to the minor version of the `ferrobridge` runtime crate (0.3.x, ferrobridge's version rule); the script refuses another version.
4. A CI job regenerates on Linux and on macOS and fails on any difference (`git diff --exit-code`). If the two platforms ever disagree, that difference is a ferrobridge finding, and the job checks only the platform the committed code comes from until it is resolved.
5. A unit test pins the number of unbound items listed at the top of `bridge.rs`, so a ferrobridge upgrade that changes coverage cannot go unnoticed.

## Alternatives considered

### Alternative 1: generate in `build.rs` (`ferrobridge-build` `generate` feature)
- **Pros**: no generated code in the repository; nothing can drift.
- **Cons**: every build, including `cargo install` and every CI job, needs libclang and the right `LIBCLANG_PATH` (FB-013); build time grows; the bridge a user gets depends on their libclang.
- **Why not chosen**: it moves a developer-only dependency onto every user.

### Alternative 2: commit the generated code without a CI check
- **Pros**: one CI job fewer; no LLVM in CI at all.
- **Cons**: hand edits and forgotten regenerations stay invisible until something breaks at run time.
- **Why not chosen**: generated code is only trustworthy if it can be reproduced.

## Consequences

### Positive
- Users and most CI jobs need no LLVM; builds are faster.
- The generated code is reviewable in diffs: a ferrobridge upgrade shows exactly what changed in the bindings and in the not-bound list, which is the data ferrobridge needs.

### Negative
- About 1 800 generated lines in the repository per bound library.
- The `regen` CI job installs libclang and `ferrobridge-cli` (a few minutes per run).

### Risks
- **Platform-dependent output** (system headers, libclang versions): checked on both platforms; a difference is logged.
- **The CLI and runtime versions drift apart**: the script checks the CLI version; the workspace pins the runtime crate.
