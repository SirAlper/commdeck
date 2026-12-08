# ADR-0004: Profiles as versioned TOML, unknown fields refused, bridges bind to loopback by default

**Date**: 2026-12-09
**Status**: proposed
**Deciders**: project owner (to accept or change)

## Context

M7 saves serial ↔ TCP bridges in profiles that the user opens again later, maybe on another machine or with a newer CommDeck. A profile is edited by hand at times. A bridge listens on a TCP port and so exposes a device (a board's console, a modem) to whoever can reach that port.

## Decision

- **Format**: TOML (`serde` + `toml`), one file per profile, with a top-level `version` (now `1`) and a list of `[[bridges]]`. Each bridge holds plain data: name, serial settings (path, baud rate, data bits, parity, stop bits, flow control, optional backend) and a TCP `bind` address.
- **Versions**: a file without `version` is refused. So is a file with a newer version, with a message that names the version and says it comes from a newer CommDeck. When the format changes, older versions are migrated in code, with a test for each.
- **Unknown fields are refused** (`deny_unknown_fields`), and the error names the field: a typo such as `baudrate` must not be ignored silently.
- **Safe bind address**: a new bridge binds to `127.0.0.1`. Any other address (`0.0.0.0`, a LAN address) is allowed but shows a warning in the UI that the device is reachable from the network. There is no authentication or encryption in v0.1, and the warning says so.

## Alternatives considered

### Alternative 1: JSON
- **Pros**: `serde_json` is everywhere.
- **Cons**: no comments, harder to edit by hand.
- **Why not chosen**: profiles are meant to be read and tweaked by people.

### Alternative 2: ignore unknown fields
- **Pros**: an older CommDeck can open a newer file that only added fields.
- **Cons**: typos are lost silently, and a bridge might bind somewhere unexpected.
- **Why not chosen**: the version field already tells old and new apart. Silence about a field that controls network exposure is worse than a refusal.

### Alternative 3: default to `0.0.0.0`
- **Pros**: works from another machine at once, as `ser2net` users expect.
- **Cons**: exposes the device to every network the machine is on.
- **Why not chosen**: a safe default, with one edit to open it up, is better for a tool without authentication.

## Consequences

### Positive
- Profiles are readable and diffable; mistakes are reported, not hidden.
- Nobody exposes a device without seeing a warning.

### Negative
- Every format change needs a migration and a test.
- Opening a newer profile in an older CommDeck fails; the message says why.

### Risks
- Users may expect `ser2net`'s defaults; the bind field and its warning are on the bridge's row.
