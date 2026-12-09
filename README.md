# CommDeck

A desktop communications manager for embedded and IoT work: a serial terminal, a TCP/UDP tool, a list of local connections and ports, an MQTT client, and serial ↔ TCP or serial ↔ MQTT bridges saved as profiles. Written in Rust with [egui](https://github.com/emilk/egui), for macOS and Linux.

CommDeck is also a field trial of [ferrobridge](https://crates.io/crates/ferrobridge) 0.3: its serial and MQTT drivers are C++ libraries ([wjwwood/serial](https://github.com/wjwwood/serial), [Eclipse Paho MQTT C++](https://github.com/eclipse-paho/paho.mqtt.cpp)) bound with ferrobridge from crates.io, and every point of friction is logged in [`docs/ferrobridge-feedback.md`](docs/ferrobridge-feedback.md).

**Status: v0.1 release candidate (serial, TCP, UDP); MQTT (v0.2) is on the main line, not yet released.** The measurement milestone is done ([M0 report](docs/plans/m0-measurement.md)); the serial terminal works (M3): open a port, send text or hex, see what arrives as text or a hex dump, and save the log; the connections panel lists the machine's TCP/UDP sockets with their processes and the serial ports (M4); the TCP/UDP tool starts a TCP server, a TCP client or a UDP socket with one click (M5); bridges expose a serial port as a TCP server, like `ser2net`, and are saved in TOML profiles (M7); the MQTT module connects to a broker, subscribes, publishes with a QoS and retain flag, and bridges join a serial port to MQTT topics (M6). Ports are reached through wjwwood/serial (bound with ferrobridge) or, optionally, the `serialport` crate; MQTT through Eclipse Paho MQTT C++ (bound with ferrobridge). Plans: [`docs/plans/`](docs/plans/), requirements: [`docs/prd/commdeck.prd.md`](docs/prd/commdeck.prd.md), decisions: [`docs/adr/`](docs/adr/README.md).

## Install

Release archives are on the [releases page](https://github.com/SirAlper/commdeck/releases): `commdeck-<version>-macos-arm64.zip` (Apple silicon, macOS 11 or newer) and `commdeck-<version>-linux-x86_64.tar.gz` (glibc 2.39 or newer: Ubuntu 24.04, Debian 13, Fedora 40 and later).

- **macOS**: unzip and move `CommDeck.app` to Applications. The app is not notarized, so the first launch needs right-click → Open → Open (or System Settings → Privacy & Security → "Open Anyway").
- **Linux**: `tar -xzf` and run `./commdeck`; `commdeck.desktop` adds it to the application menu (see [`docs/releasing.md`](docs/releasing.md#linux-requirements)). Serial ports need the device group (`dialout` on Debian and Ubuntu).

Each archive carries `THIRD_PARTY_NOTICES`. On Intel Macs and other Linux architectures, build from source.

## Building

Rust 1.95 or newer.

```bash
git clone --recurse-submodules https://github.com/SirAlper/commdeck
cd commdeck
cargo run -p commdeck
```

On Linux (Debian/Ubuntu), eframe needs:

```bash
sudo apt-get install libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev libxkbcommon-dev libssl-dev
```

The serial and MQTT crates compile their vendored C and C++ sources, so a C++17 compiler is needed (Xcode command line tools, or `g++`); in an existing clone, `git submodule update --init --recursive` fetches them. libclang is only needed to regenerate the committed bindings (`scripts/regen-serial.sh`, `scripts/regen-mqtt.sh`).

## Trying the serial terminal without a device

```bash
socat -d -d pty,raw,echo=0,link=/tmp/commdeck-a pty,raw,echo=0,link=/tmp/commdeck-b &
cargo run -p commdeck            # open /tmp/commdeck-a in the window
cat /tmp/commdeck-b              # what the window sends
echo hello > /tmp/commdeck-b     # shows in the window
```

`cargo run -p commdeck --features serialport` adds a backend picker with the pure Rust `serialport` crate. `RUST_LOG=debug` makes the log on stderr more verbose.

## Trying MQTT with a local broker

```bash
mosquitto -p 1883 &                      # Homebrew puts it in $(brew --prefix)/sbin
cargo run -p commdeck                    # MQTT module: connect to 127.0.0.1:1883, subscribe to demo/#
mosquitto_pub -t demo/hello -m hi        # shows in the window
mosquitto_sub -t 'demo/#' -v             # what the window publishes
```

Bridges saved in a profile connect anonymously: a broker that needs a user name and password works in the MQTT module, where they are typed for the session and never saved ([ADR-0007](docs/adr/0007-mqtt-in-frames-and-bridges.md)).

## Development

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --all-features   # the serial tests need socat, the MQTT tests mosquitto (brew/apt)
cargo deny check
```

Releases: [`docs/releasing.md`](docs/releasing.md) and [`CHANGELOG.md`](CHANGELOG.md). ferrobridge findings are filed upstream with [`docs/ferrobridge-issue-template.md`](docs/ferrobridge-issue-template.md).

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option. Vendored C++ libraries keep their own licenses ([ADR-0005](docs/adr/0005-licenses-and-vendoring.md)).

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in this project by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
