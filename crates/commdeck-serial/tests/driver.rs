//! `SerialDriver` on its endpoint thread, over a `socat` pty pair, for every enabled backend (M3 T3.2).

mod support;

use std::sync::Arc;
use std::time::{Duration, Instant};

use commdeck_core::{Command, EndpointErrorKind, Event, Frame, spawn};
use commdeck_serial::{Backend, SerialConfig, SerialDriver, SerialPort, SerialSpec};
use support::{PtyPair, path, read_up_to};

const WITHIN: Duration = Duration::from_secs(5);

fn config(backend: Backend, path: String) -> SerialConfig {
    // See tests/conformance.rs: serialport cannot set a baud rate on a macOS pty.
    let config = SerialConfig::new(path);
    if cfg!(target_os = "macos") && format!("{backend:?}") == "Serialport" {
        SerialConfig {
            baud_rate: 0,
            ..config
        }
    } else {
        config
    }
}

fn next(handle: &commdeck_core::EndpointHandle) -> Event {
    match handle.events().recv_timeout(WITHIN) {
        Ok(event) => event,
        Err(error) => panic!("no event within 5 s: {error}"),
    }
}

#[test]
fn bytes_flow_both_ways_through_the_endpoint_thread() {
    for &backend in Backend::ALL {
        let Some(pair) = PtyPair::start() else { return };
        let spec = SerialSpec {
            config: config(backend, path(&pair.a())),
            backend,
        };
        let handle = spawn::<SerialDriver>(spec, Arc::new(|| {}));
        assert_eq!(next(&handle), Event::Opened, "{backend:?}");

        let mut other = SerialPort::open_with(backend, &config(backend, path(&pair.b()))).unwrap();
        other.write_all(b"from the device\n").unwrap();
        let deadline = Instant::now() + WITHIN;
        let mut received = Vec::new();
        while received.len() < 16 {
            assert!(
                Instant::now() < deadline,
                "{backend:?}: got only {received:?}"
            );
            if let Ok(Event::Rx(stamped)) = handle.events().recv_timeout(Duration::from_millis(50))
            {
                received.extend_from_slice(&stamped.value.data);
            }
        }
        assert_eq!(received, b"from the device\n", "{backend:?}");

        handle
            .send(Command::Send(Frame::new(&b"to the device\n"[..])))
            .unwrap();
        assert!(matches!(next(&handle), Event::Tx(_)), "{backend:?}");
        assert_eq!(
            read_up_to(&mut other, 14, WITHIN).unwrap(),
            b"to the device\n",
            "{backend:?}"
        );
        handle.close_and_join();
    }
}

#[test]
fn a_missing_port_is_an_error_then_closed() {
    for &backend in Backend::ALL {
        let spec = SerialSpec {
            config: SerialConfig::new("/dev/does-not-exist"),
            backend,
        };
        let handle = spawn::<SerialDriver>(spec, Arc::new(|| {}));
        match next(&handle) {
            Event::Error(error) => assert_eq!(
                error.kind,
                EndpointErrorKind::NotFound,
                "{backend:?}: {error}"
            ),
            other => panic!("{backend:?}: expected an error, got {other:?}"),
        }
        assert_eq!(next(&handle), Event::Closed, "{backend:?}");
    }
}
