# ADR-0007: MQTT in frames, controls and bridge profiles

**Date**: 2026-12-09
**Status**: proposed
**Deciders**: project owner (to accept or change)

## Context

M6 adds MQTT through `commdeck-mqtt`, a binding crate over Eclipse Paho MQTT C++ (ADR-0002, ADR-0003). The core types were made for byte streams: a `Frame` is bytes with a time and an optional peer, `Control` is a small `Copy` enum of line settings, and a bridge profile (ADR-0004) joins a serial port to a TCP server. An MQTT message also has a topic, a QoS and a retain flag; subscriptions change at run time; and a serial ↔ MQTT bridge needs a broker, topics and a QoS saved in the profile. Version 1 profiles from v0.1 must keep loading, and a v0.1 build must not half-read a file it does not understand.

## Decision

1. `Frame` gets an optional `mqtt: Option<MqttMeta>` (topic, `Qos`, retain). Drivers that are not MQTT leave it `None`; `MqttDriver` sets it on what it receives and reads it on what it sends, falling back to its default publish topic.
2. `Control` gains `Subscribe { filter, qos }` and `Unsubscribe(filter)`, so it is no longer `Copy`. Other drivers answer them with `Unsupported`, the default for any control a driver does not have.
3. Profiles go to `version = 2`. A bridge has either `tcp` or `mqtt` settings, never both. A profile is written with the lowest version that holds it: without MQTT bridges it stays `version = 1`, readable by v0.1. An MQTT bridge in a `version = 1` file is refused with a message naming the version.
4. Profiles hold no credentials: a bridge connects anonymously, and a user name and password are typed in the MQTT module for that session only.
5. A bridge drops data for a side that cannot take it: one that is not open, or a server whose clients are all gone. An MQTT side has no peers, so data goes to it whenever it is open.
6. Paho is the only MQTT backend. The `rumqttc` fallback of ADR-0002 is not written, because the Paho binding works (12 of 12 facade items bound).

## Alternatives considered

### Alternative 1: A separate MQTT event type beside `Frame`
- **Pros**: `Frame` stays a byte record; no `Option` that most drivers leave empty.
- **Cons**: the traffic view, the bridge and the endpoint runtime would each need a second path for MQTT messages.
- **Why not chosen**: one optional field costs less than two event paths, and a bridge passes bytes either way.

### Alternative 2: Always write `version = 2`
- **Pros**: one writer; the version says which build saved the file.
- **Cons**: a v0.2 build would rewrite every v0.1 profile into one v0.1 can no longer open, even with no MQTT bridge in it.
- **Why not chosen**: the lowest version keeps files shared between versions working.

### Alternative 3: Save the broker password in the profile
- **Pros**: an authenticated bridge starts with one click.
- **Cons**: a plain-text secret in a file people share and commit.
- **Why not chosen**: a keychain is a feature of its own; until then a bridge needs a broker that takes anonymous clients, and the docs say so.

## Consequences

### Positive
- MQTT messages travel through the existing runtime, traffic view and bridge without a second path.
- v0.1 profiles load unchanged, and a profile without MQTT stays readable by v0.1.
- No new pure Rust MQTT dependency; the ferrobridge trial covers both C++ libraries.

### Negative
- `Control` is no longer `Copy`; senders clone it.
- Bridges to brokers that need a password cannot be saved yet.
- Building CommDeck compiles Paho C and C++ (about 40 files) from the submodule, which must be checked out recursively.

### Risks
- A v0.1 build opening a v2 profile refuses it: the message names the version, and the changelog says so.
- Paho's build flags come from its CMake files, not from CMake itself: CI builds it on macOS and Linux, and a Paho update is checked against its `CMakeLists.txt`.
