# Changelog

All notable changes to CommDeck are listed here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.0] - unreleased

The first release: serial, TCP and UDP work on macOS and Linux. MQTT comes in v0.2.

### Added
- **Serial terminal**: open a port with its settings (baud, data bits, parity, stop bits, flow control), send text or hex with a line ending, see what arrives as text or as a hex dump with timestamps, and save the log to a file. The ports are listed with their descriptions.
- **Two serial backends**: [wjwwood/serial](https://github.com/wjwwood/serial) (C++, bound with [ferrobridge](https://crates.io/crates/ferrobridge) 0.3; the default and the one in the release archives) and the pure Rust [`serialport`](https://crates.io/crates/serialport) crate (the `serialport` feature, for builds from source).
- **Connections panel**: the machine's TCP and UDP sockets with their state and owning process (Linux `/proc`, macOS `lsof`), filtered by protocol, state or text, next to the serial ports.
- **TCP/UDP tool**: a TCP server (every client listed; send to one or to all), a TCP client, or a UDP socket with a default peer, using the same send box and traffic view as the terminal.
- **Serial ↔ TCP bridges**: expose a serial port as a TCP server, like `ser2net`, with byte counters and the connected clients; bridges are saved in versioned TOML profiles. The default bind address is `127.0.0.1`, and any other address shows a warning.
- Release archives: a macOS `.app` (Apple silicon, ad-hoc signed) and a Linux x86_64 tarball, each with `THIRD_PARTY_NOTICES`.

[Unreleased]: https://github.com/SirAlper/commdeck/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/SirAlper/commdeck/releases/tag/v0.1.0
