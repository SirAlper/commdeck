# ferrobridge feedback log

CommDeck uses [ferrobridge](https://crates.io/crates/ferrobridge-cli) 0.3 from crates.io the way an outside user would. Every point of friction is recorded here as one row: a bug, a missing feature, a confusing message, a heavy annotation burden, a gap in the documentation. "I did not know this and searched the README for it" counts too.

**Flow:**
1. Add a row the moment you hit it (short), with the next free `FB-NNN` id. Code and annotations that exist because of a finding carry its id (`// FB-003`).
2. If it can be reproduced, open an issue in the ferrobridge repository and put the link in the "Issue" column, with the smallest header that shows it if possible (it becomes a ferrobridge fixture).
3. When the next ferrobridge milestone is planned, this table is read together with the other feedback.

**Severity:** 🔴 blocking (no workaround) · 🟠 workaround exists · 🟡 annoying · 🔵 documentation.

**Environment:** ferrobridge-cli 0.3.0 (`cargo install --locked`), macOS (arm64), Homebrew LLVM; exact versions are in the M0 report (`docs/plans/m0-measurement.md`).

| ID | Date | Library | What happened | Severity | Workaround | Issue |
|---|---|---|---|---|---|---|

## Summary numbers (from the M0 measurement)
| Library | Bound without config / total | With annotations | Annotation lines | Facade (functions / lines) |
|---|---|---|---|---|
| wjwwood/serial | ? | ? | ? | ? |
| Paho MQTT C++ | ? | ? | ? | ? |
