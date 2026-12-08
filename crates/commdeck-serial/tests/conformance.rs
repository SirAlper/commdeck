//! The same behaviour from every enabled backend, over a `socat` pseudo-terminal pair (M2 T2.4,
//! T2.5). Run both: `cargo test -p commdeck-serial --all-features`.

mod support;

use std::time::{Duration, Instant};

use commdeck_serial::{Backend, ErrorKind, SerialConfig, SerialPort, list_ports_with};
use support::{PtyPair, path, read_up_to};

const WITHIN: Duration = Duration::from_secs(5);

/// The default settings for a pty at `path`.
///
/// On macOS, `serialport` sets every non-zero baud rate with the `IOSSIOSPEED` ioctl, which fails on
/// a pseudo-terminal with `ENOTTY` ("Not a typewriter"; noted in serialport 4.10.1
/// `src/posix/termios.rs:93-97`); a baud rate of 0 skips the ioctl. wjwwood/serial opens ptys at
/// any standard rate. A pty has no line speed, so the tests lose nothing.
fn pty_config(backend: Backend, path: String) -> SerialConfig {
    let config = SerialConfig::new(path);
    if cfg!(target_os = "macos") && is_serialport(backend) {
        SerialConfig {
            baud_rate: 0,
            ..config
        }
    } else {
        config
    }
}

#[cfg(feature = "serialport")]
fn is_serialport(backend: Backend) -> bool {
    backend == Backend::Serialport
}

#[cfg(not(feature = "serialport"))]
fn is_serialport(_: Backend) -> bool {
    false
}

/// Opens both ends of a fresh pty pair with `backend`.
fn open_pair(backend: Backend) -> Option<(PtyPair, SerialPort, SerialPort)> {
    let pair = PtyPair::start()?;
    let a = SerialPort::open_with(backend, &pty_config(backend, path(&pair.a())))
        .unwrap_or_else(|e| panic!("{backend:?}: opening end a: {e}"));
    let b = SerialPort::open_with(backend, &pty_config(backend, path(&pair.b())))
        .unwrap_or_else(|e| panic!("{backend:?}: opening end b: {e}"));
    Some((pair, a, b))
}

#[test]
fn text_and_every_byte_value_round_trip_both_ways() {
    let every_byte: Vec<u8> = (0..=255).collect();
    for &backend in Backend::ALL {
        let Some((_pair, mut a, mut b)) = open_pair(backend) else {
            return;
        };
        for message in [b"hello, CommDeck\r\n".as_slice(), &every_byte] {
            a.write_all(message)
                .unwrap_or_else(|e| panic!("{backend:?}: write a: {e}"));
            let got = read_up_to(&mut b, message.len(), WITHIN).unwrap();
            assert_eq!(got, message, "{backend:?}: a -> b");

            b.write_all(message)
                .unwrap_or_else(|e| panic!("{backend:?}: write b: {e}"));
            let got = read_up_to(&mut a, message.len(), WITHIN).unwrap();
            assert_eq!(got, message, "{backend:?}: b -> a");
        }
    }
}

#[test]
fn bytes_available_sees_pending_bytes() {
    for &backend in Backend::ALL {
        let Some((_pair, mut a, mut b)) = open_pair(backend) else {
            return;
        };
        assert_eq!(
            b.bytes_available().unwrap(),
            0,
            "{backend:?}: nothing sent yet"
        );
        a.write_all(b"12345").unwrap();
        let deadline = Instant::now() + WITHIN;
        while b.bytes_available().unwrap() < 5 {
            assert!(
                Instant::now() < deadline,
                "{backend:?}: the 5 bytes never showed up"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(
            read_up_to(&mut b, 5, WITHIN).unwrap(),
            b"12345",
            "{backend:?}"
        );
    }
}

#[test]
fn a_read_with_nothing_to_read_returns_zero_after_the_timeout() {
    for &backend in Backend::ALL {
        let Some((_pair, _a, mut b)) = open_pair(backend) else {
            return;
        };
        let mut buf = [0u8; 16];
        let started = Instant::now();
        let n = b
            .read(&mut buf)
            .unwrap_or_else(|e| panic!("{backend:?}: a timed-out read is not an error: {e}"));
        let waited = started.elapsed();
        assert_eq!(n, 0, "{backend:?}");
        assert!(
            waited >= Duration::from_millis(15),
            "{backend:?}: returned after {waited:?}, before the 20 ms timeout"
        );
        assert!(
            waited < Duration::from_secs(1),
            "{backend:?}: waited {waited:?}"
        );
    }
}

#[test]
fn an_empty_write_and_an_empty_read_do_nothing() {
    for &backend in Backend::ALL {
        let Some((_pair, mut a, _b)) = open_pair(backend) else {
            return;
        };
        a.write_all(&[])
            .unwrap_or_else(|e| panic!("{backend:?}: {e}"));
        assert_eq!(a.read(&mut []).unwrap(), 0, "{backend:?}");
    }
}

#[test]
fn listing_ports_works() {
    for &backend in Backend::ALL {
        // pty paths are not expected in the list (on macOS only `/dev/cu.*` devices, M0 T0.3).
        let ports = list_ports_with(backend).unwrap_or_else(|e| panic!("{backend:?}: {e}"));
        for port in &ports {
            assert!(!port.path.is_empty(), "{backend:?}: {port:?}");
        }
    }
}

#[test]
fn opening_a_missing_port_is_not_found_with_the_backends_text() {
    for &backend in Backend::ALL {
        let error = SerialPort::open_with(backend, &SerialConfig::new("/dev/does-not-exist"))
            .err()
            .unwrap_or_else(|| panic!("{backend:?}: opened a port that does not exist"));
        assert_eq!(error.kind(), ErrorKind::NotFound, "{backend:?}: {error}");
        assert!(!error.message().is_empty(), "{backend:?}");
    }
}

#[test]
fn writing_after_the_other_side_is_gone_fails_without_hanging() {
    for &backend in Backend::ALL {
        let Some((mut pair, mut a, b)) = open_pair(backend) else {
            return;
        };
        drop(b);
        pair.stop();
        let started = Instant::now();
        let mut result = Ok(());
        // A few writes: the first may still land in a kernel buffer.
        for _ in 0..10 {
            result = a.write_all(&[0x55; 64]);
            if result.is_err() {
                break;
            }
        }
        assert!(
            started.elapsed() < WITHIN,
            "{backend:?}: writing hung for {:?}",
            started.elapsed()
        );
        let error = result
            .err()
            .unwrap_or_else(|| panic!("{backend:?}: writes to a closed pty succeeded"));
        assert_eq!(error.kind(), ErrorKind::Io, "{backend:?}: {error}");
    }
}
