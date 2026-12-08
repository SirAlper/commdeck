//! End to end: a serial ↔ TCP bridge over a `socat` pty pair and real TCP clients.

#[allow(dead_code)]
#[path = "../../commdeck-serial/tests/support/mod.rs"]
mod support;

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::time::{Duration, Instant};

use commdeck::bridges::BridgeEntry;
use commdeck_core::bridge::BridgeStats;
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

fn client(addr: SocketAddr) -> TcpStream {
    let stream = TcpStream::connect(addr).unwrap_or_else(|e| panic!("connecting to {addr}: {e}"));
    if let Err(error) = stream.set_read_timeout(Some(Duration::from_secs(5))) {
        panic!("{error}");
    }
    stream
}

#[test]
fn bytes_flow_both_ways_and_the_port_survives_clients() {
    let Some(pair) = PtyPair::start() else { return };
    let mut device = SerialPort::open(&SerialConfig::new(path(&pair.b()))).unwrap();

    let mut entry = BridgeEntry::new("pty");
    entry.form.path = path(&pair.a());
    entry.bind = "127.0.0.1:0".to_owned();
    assert!(entry.start(Arc::new(|| {})));
    let addr = until(&entry, "the bind", |s| s.b_bound);
    until(&entry, "the serial side", |s| s.a_open.then_some(()));

    let mut first = client(addr);
    until(&entry, "the first client", |s| {
        (s.b_peers.len() == 1).then_some(())
    });
    device.write_all(b"boot ok\n").unwrap();
    let mut buf = [0; 8];
    first.read_exact(&mut buf).unwrap();
    assert_eq!(&buf, b"boot ok\n");

    first.write_all(b"help\r").unwrap();
    assert_eq!(
        read_up_to(&mut device, 5, Duration::from_secs(5)).unwrap(),
        b"help\r"
    );

    drop(first);
    until(&entry, "the disconnect", |s| {
        s.b_peers.is_empty().then_some(())
    });
    assert!(
        entry.stats().is_some_and(|s| s.running && s.a_open),
        "the serial port stays open"
    );

    let mut second = client(addr);
    until(&entry, "the second client", |s| {
        (s.b_peers.len() == 1).then_some(())
    });
    device.write_all(b"again").unwrap();
    let mut buf = [0; 5];
    second.read_exact(&mut buf).unwrap();
    assert_eq!(&buf, b"again");

    let stats = until(&entry, "the counters", |s| {
        (s.a_to_b == 13 && s.b_to_a == 5).then_some(s.clone())
    });
    assert!(stats.errors.is_empty(), "{:?}", stats.errors);

    entry.stop();
    assert!(!entry.is_running());
    assert_eq!(
        commdeck_core::live_endpoint_threads(),
        0,
        "both endpoint threads are joined"
    );
    TcpListener::bind(addr).expect("the port is free after stop");
}
