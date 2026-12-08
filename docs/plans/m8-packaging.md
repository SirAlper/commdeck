# Plan: Milestone 8 — v0.1 release

**Source PRD**: `docs/prd/commdeck.prd.md`
**Selected Milestone**: M8 — A downloadable release for macOS and Linux; the ferrobridge findings are filed as issues.
**Complexity**: Medium
**Status**: done on the repository side (2026-12-09); the tag, the release and the issues wait for the owner. Approved by the owner on 2026-12-09 (all remaining milestone plans approved together).

## Summary
v0.1 ships as downloadable archives built by CI from a `v*` tag: a macOS `.app` in a zip and a Linux tarball, each with the licenses and `THIRD_PARTY_NOTICES` (ADR-0005). The release is a **draft**: the owner reviews it and publishes it, and pushes the tag. The ferrobridge feedback log gets a filing summary: every finding is either "to file" with a draft ready or "won't file" with a reason. The owner files the issues; nothing is filed from here.

Out of scope, for the owner: pushing the `v0.1.0` tag, publishing the GitHub release, publishing to crates.io (the open PRD question stays open, see Risks), filing the issues.

## Patterns to Mirror
| Category | Source | Pattern |
|---|---|---|
| Scripts | `scripts/regen-serial.sh` | `set -euo pipefail`, run from the repo root, one job per script |
| CI | `.github/workflows/ci.yml` | `ubuntu-24.04` and `macos-15`, `dtolnay/rust-toolchain`, `Swatinem/rust-cache`, submodules |
| Licenses | `deny.toml`, ADR-0005 | Per-crate exceptions with reasons; the same list in the notices config |

## Files to Change
| File | Action | Why |
|---|---|---|
| `scripts/package-macos.sh` | CREATE | `CommDeck.app` (Info.plist, binary, licenses), ad-hoc signed, zipped |
| `scripts/package-linux.sh` | CREATE | `commdeck-<version>-linux-<arch>.tar.gz` with the binary, `.desktop` file, docs and licenses |
| `scripts/notices.sh`, `about.toml`, `about.hbs`, `packaging/notices-vendored.md` | CREATE | `THIRD_PARTY_NOTICES`: generated for Rust crates (`cargo about`), plus the hand-kept part for vendored C++ and the bundled fonts |
| `packaging/Info.plist.in`, `packaging/commdeck.desktop` | CREATE | Bundle and desktop metadata |
| `.github/workflows/release.yml` | CREATE | On a `v*` tag: build both archives, upload them to a draft release |
| `CHANGELOG.md`, `docs/releasing.md` | CREATE | What v0.1.0 holds; the release checklist |
| `Cargo.toml`, `Cargo.lock` | UPDATE | Version 0.1.0 |
| `docs/ferrobridge-feedback.md` | UPDATE | The v0.1 filing summary (T8.3) |
| `README.md`, `AGENTS.md`, PRD | UPDATE | Download and install notes; status |

## Tasks

### T8.1 — Archives
- **Action**: `package-macos.sh` builds `--release` with the default features (`fb`, so the MPL-2.0 `serialport` backend is not in the release) and assembles `dist/CommDeck.app`: `Contents/MacOS/commdeck`, `Contents/Info.plist` (identifier, version from Cargo, `LSMinimumSystemVersion`, `NSHighResolutionCapable`), `Contents/Resources/` with the licenses and notices. It signs the bundle ad hoc (`codesign -s -`, needed on arm64 and not a Developer ID) and zips it with `ditto`. `package-linux.sh` does the same for a tarball, with a `.desktop` file. Both print a SHA-256. `cargo-deb` is left for later.
- **Validate**: the bundle passes `codesign --verify`, `plutil -lint` accepts the plist, and `open dist/CommDeck.app` starts the window (checked by hand once, recorded in Results). The Linux tarball is built by the release workflow; its layout is checked by the script's own listing.

### T8.2 — Release
- **Action**: `CHANGELOG.md` (Keep a Changelog). `docs/releasing.md`: bump the version, update the changelog and notices, run the checks, tag, check the draft, publish; plus the ADR-0005 item, "re-read the hand-kept notices when the submodule or the egui fonts change". `release.yml` on `v*` tags: a matrix (`macos-15` arm64, `ubuntu-24.04` x86_64) runs the scripts and uploads to a draft release with `gh release`; it checks that the tag matches the Cargo version. The workspace version becomes 0.1.0.
- **Validate**: the workflow is checked by running both scripts locally (macOS) and, for Linux, by the same commands as CI; the tag itself is pushed by the owner.

### T8.3 — ferrobridge filing summary
- **Action**: a section in `docs/ferrobridge-feedback.md` that maps every FB id to "to file (owner)" or "won't file" with a reason, groups findings that are one issue upstream, and gives each issue to file a minimal header in the issue template's form.
- **Validate**: all 22 ids appear exactly once in the summary.

## Validation
```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
cargo deny check
scripts/package-macos.sh && codesign --verify --deep dist/CommDeck.app
bash -n scripts/package-linux.sh
```

## Risks
| Risk | Likelihood | Mitigation |
|---|---|---|
| Gatekeeper blocks an unsigned download | High | Documented: right-click → Open, or System Settings → Privacy & Security → Open Anyway; signing and notarization need a paid Apple account (owner's decision) |
| The Linux binary needs a recent glibc (built on Ubuntu 24.04) | Medium | Stated in the README; an older builder image is a later option |
| The hand-kept notices drift | Medium | A release checklist item (ADR-0005) |
| crates.io: the vendored C++ must travel in the package | Medium | Not decided here; the PRD question stays open for the owner, binaries only for v0.1 |

## Acceptance
- [x] All tasks complete (the owner's steps are listed under Results)
- [x] Validation passes
- [x] Patterns mirrored, not reinvented

## Results (2026-12-09)

**Archives** (T8.1):
- `scripts/package-macos.sh` builds `dist/CommDeck.app` and `dist/commdeck-0.1.0-macos-arm64.zip` (5.7 MB) in about a minute from a warm cache.
  - The binary's minimum is macOS 11.0 (`LC_BUILD_VERSION`), the same for Rust and the vendored C++ (`MACOSX_DEPLOYMENT_TARGET`).
  - It links only system libraries and frameworks.
  - The signature is ad hoc (`Signature=adhoc`, identifier `io.github.siralper.commdeck`), and `codesign --verify --deep --strict` passes.
  - `open dist/CommDeck.app` started the app through LaunchServices; it quit cleanly on a quit Apple event.
- `scripts/package-linux.sh` builds the tarball with the binary, `commdeck.desktop`, the licenses, `THIRD_PARTY_NOTICES`, README and changelog. It is checked by the release workflow, which runs on pull requests that change the packaging (no Linux machine here).
- The window's app id is now `commdeck`, so Wayland and X11 match it to the `.desktop` file.
- `[profile.release]`: thin LTO and stripped symbols.
- `cargo-deb` is left for later.

**Notices** (ADR-0005): `scripts/notices.sh` writes `THIRD_PARTY_NOTICES` (about 5,900 lines):
- Part 1 is the hand-kept list (`packaging/notices-vendored.txt`) followed by the license texts it names, copied from their sources when the file is built: the serial submodule's `LICENSE` and the five font license files of `epaint_default_fonts`. Only the list is kept by hand.
- Part 2 comes from `cargo about` 0.9.3 (`about.toml`, `about.hbs`) for the default features on the two release targets. Its accepted licenses are `deny.toml`'s, without MPL-2.0, because `serialport` is not in a release.

**Release** (T8.2):
- `CHANGELOG.md` (0.1.0, still "unreleased").
- `docs/releasing.md`: the archives, an 8-step checklist with the ADR-0005 notices item, first launch on macOS (Gatekeeper), Linux requirements (glibc 2.39, `dialout`), and what is not done (crates.io, Windows).
- `.github/workflows/release.yml`:
  - a `v*` tag builds both archives, checks that the tag matches the Cargo version, takes the notes from the changelog section and creates a **draft** release;
  - `workflow_dispatch` and packaging pull requests build only, as a dry run.
- The workspace version is 0.1.0.

**ferrobridge** (T8.3):
- `docs/ferrobridge-issues-v0.1.md` has 19 issue drafts covering 21 findings, ordered by cost. FB-013 is not filed, with its reason.
- Every draft that has a header was run with ferrobridge-cli 0.3.0 and shows its finding.
- Two details appear only on the full wjwwood/serial header:
  - FB-004: `suggest` prints a draft for the small header;
  - FB-008: the error is printed once.
- The filing summary in `docs/ferrobridge-feedback.md` maps all 22 ids.
- No new friction was found in M8, so there is nothing new to log.

**For the owner**:
1. Merge the stacked PRs.
2. Date the changelog and tag `v0.1.0` (`docs/releasing.md`).
3. Check the draft release and publish it.
4. File the 19 issues and put their links in the feedback log.
5. Decide on crates.io and on Developer ID signing.
