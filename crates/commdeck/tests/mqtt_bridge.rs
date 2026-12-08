//! End to end: a serial ↔ MQTT bridge (T7.3) over a `socat` pty pair and a local `mosquitto`.
//! In its own test binary, so that its endpoint threads are the only ones counted.

#[allow(dead_code)]
#[path = "../../commdeck-serial/tests/support/mod.rs"]
mod support;

#[path = "../../commdeck-mqtt/tests/support/mod.rs"]
mod broker;

use std::sync::Arc;
use std::time::{Duration, Instant};

use broker::Broker;
use commdeck::bridges::{BridgeEntry, BridgeKind};
use commdeck_core::Qos;
use commdeck_core::bridge::BridgeStats;
use commdeck_mqtt::{ConnectOptions, Session};
use commdeck_serial::{SerialConfig, SerialPort};
use support::{PtyPair, path, read_up_to};

fn until<T>(entry: &BridgeEntry, what: &str, check: impl Fn(&BridgeStats) -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(found) = entry.stats().as_ref().and_then(&check) {
            return found;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for {what}: {entry:?}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The next message on `session` within 5 s.
fn next_payload(session: &mut Session) -> Vec<u8> {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        match session.try_receive(Duration::from_millis(100)) {
            Ok(Some(message)) => return message.payload,
            Ok(None) => {}
            Err(error) => panic!("receiving failed: {error}"),
        }
    }
    panic!("no message within 5 s");
}

#[test]
fn device_lines_reach_a_topic_and_topic_messages_reach_the_device() {
    let Some(pair) = PtyPair::start() else { return };
    let Some(broker) = Broker::start() else {
        return;
    };
    let mut device = SerialPort::open(&SerialConfig::new(path(&pair.b()))).unwrap();
    let mut listener = Session::connect(&ConnectOptions::new("127.0.0.1", broker.port())).unwrap();
    listener.subscribe("bench/out", Qos::AtLeastOnce).unwrap();

    let mut entry = BridgeEntry::new("bench");
    entry.form.path = path(&pair.a());
    entry.kind = BridgeKind::Mqtt;
    entry.mqtt.port = broker.port().to_string();
    entry.mqtt.subscribe = "bench/in".to_owned();
    entry.mqtt.publish = "bench/out".to_owned();
    entry.mqtt.qos = Qos::AtLeastOnce;
    assert!(entry.start(Arc::new(|| {})));
    until(&entry, "both sides", |s| {
        (s.a_open && s.b_open).then_some(())
    });

    // A line in two pieces becomes one message, without its line ending.
    device.write_all(b"temp=2").unwrap();
    device.write_all(b"1.5\r\nhum=40\n").unwrap();
    assert_eq!(next_payload(&mut listener), b"temp=21.5");
    assert_eq!(next_payload(&mut listener), b"hum=40");

    broker.publish("bench/in", "reboot", &["-q", "1"]);
    assert_eq!(
        read_up_to(&mut device, 6, Duration::from_secs(5)).unwrap(),
        b"reboot"
    );

    let stats = until(&entry, "the counters", |s| {
        (s.a_to_b == 18 && s.b_to_a == 6).then_some(s.clone())
    });
    assert!(stats.errors.is_empty(), "{:?}", stats.errors);
    assert_eq!(stats.discarded, 0);

    entry.stop();
    assert!(!entry.is_running());
    assert_eq!(
        commdeck_core::live_endpoint_threads(),
        0,
        "both endpoint threads are joined"
    );
}
