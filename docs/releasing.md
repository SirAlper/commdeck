# Releasing CommDeck

A release is a `vX.Y.Z` tag. The tag runs `.github/workflows/release.yml`, which builds the archives on macOS (Apple silicon) and Linux (x86_64) and attaches them to a **draft** GitHub release. Nothing is published until the owner publishes the draft.

## Archives
| File | Built by | Contents |
|---|---|---|
| `commdeck-X.Y.Z-macos-arm64.zip` | `scripts/package-macos.sh` | `CommDeck.app`, ad-hoc signed (not a Developer ID, not notarized); licenses, `THIRD_PARTY_NOTICES`, README and changelog in `Contents/Resources` |
| `commdeck-X.Y.Z-linux-x86_64.tar.gz` | `scripts/package-linux.sh` | `commdeck`, `commdeck.desktop`, licenses, `THIRD_PARTY_NOTICES`, README, changelog |
| `*.sha256` | both | The archive's SHA-256 |

Both use the default features: the wjwwood/serial backend bound with ferrobridge. The `serialport` backend (MPL-2.0) is only in builds from source.

Both scripts run locally on their own OS and need `cargo-about` (`cargo install cargo-about --version 0.9.3 --locked --features cli`). The archives go to `dist/` (not tracked).

## Checklist
1. **Version**: set `version` in `[workspace.package]` and the three internal `version = "…"` entries in the root `Cargo.toml`; run `cargo update -w`.
2. **Changelog**: move the entries from `[Unreleased]` to a `## [X.Y.Z] - YYYY-MM-DD` section and update the links at the end. The release notes are this section; the workflow fails without it.
3. **Notices (ADR-0005)**: if the `vendor/serial` submodule, another vendored C++ library (Paho in v0.2) or `epaint_default_fonts` changed since the last release, re-read `packaging/notices-vendored.txt` and the file list in `scripts/notices.sh`. The license texts are copied from their sources; only the list is kept by hand. A new license in `deny.toml` goes into `about.toml`'s `accepted` list too.
4. **Checks**: CI is green on `main`, and locally:
   ```bash
   cargo fmt --all --check && cargo clippy --workspace --all-targets --all-features -- -D warnings
   cargo test --workspace --all-features
   cargo deny check
   scripts/package-macos.sh && open dist/CommDeck.app    # or scripts/package-linux.sh on Linux
   ```
   The packaging can also be tried in CI without a tag: Actions → Release → Run workflow (the archives are kept as workflow artifacts).
5. **ferrobridge**: the filing summary in `docs/ferrobridge-feedback.md` is current, and every finding marked "to file" has an issue link.
6. **Tag**: `git tag -a vX.Y.Z -m "CommDeck X.Y.Z"` on `main`, then `git push origin vX.Y.Z`. The workflow checks that the tag matches the Cargo version.
7. **Draft**: download both archives from the draft and check them:
   - macOS: unzip, open `CommDeck.app` (see "First launch on macOS"), open a serial port or start a TCP server.
   - Linux: `tar -xzf`, run `./commdeck`.
   - `shasum -a 256 -c *.sha256`.
8. **Publish** the draft.

## First launch on macOS
The app is not notarized, so Gatekeeper refuses the first launch of a downloaded copy. Either right-click (or Control-click) `CommDeck.app` → Open → Open, or try to open it once and then choose System Settings → Privacy & Security → "Open Anyway". From a terminal, `xattr -dr com.apple.quarantine CommDeck.app` removes the download mark.

Signing with a Developer ID and notarizing need a paid Apple Developer account; that is the owner's decision and is not part of v0.1.

## Linux requirements
The binary is built on Ubuntu 24.04, so it needs glibc 2.39 or newer (Ubuntu 24.04, Debian 13, Fedora 40 and later). It runs on X11 or Wayland. To add it to the application menu, copy `commdeck` onto `PATH` (for example `~/.local/bin`) and `commdeck.desktop` into `~/.local/share/applications/`. Serial ports need access to the device group (`dialout` on Debian and Ubuntu, `uucp` on Arch).

## Not done here
- **crates.io**: not published for v0.1 (open PRD question). `commdeck-serial` compiles the vendored C++ sources, so publishing it means packaging the submodule's files into the crate (ADR-0005).
- **Windows**: not a target (PRD).
