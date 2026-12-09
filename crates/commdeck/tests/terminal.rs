//! End to end: the serial terminal, driven through its UI, talks to the other end of a
//! `socat` pty pair, and closing the application joins every endpoint thread.

#[allow(dead_code)]
#[path = "../../commdeck-serial/tests/support/mod.rs"]
mod support;

use std::sync::Mutex;
use std::time::{Duration, Instant};

use commdeck::CommDeckApp;
use commdeck::log::Direction;
use commdeck::terminal::ConnectionState;
use commdeck_serial::{SerialConfig, SerialPort};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use support::{PtyPair, path, read_up_to};

/// The tests count live endpoint threads, a process-wide number: they run one at a time.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// Steps the UI until `done` holds, or fails after 5 s.
fn step_until(
    harness: &mut Harness<'_, CommDeckApp>,
    what: &str,
    done: impl Fn(&CommDeckApp) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !done(harness.state()) {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for {what}: {:?}",
            harness.state().serial
        );
        harness.step();
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_line_goes_out_and_the_reply_comes_back_then_closing_joins_the_thread() {
    let _one = ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(pair) = PtyPair::start() else { return };
    let mut other_end = SerialPort::open(&SerialConfig::new(path(&pair.b()))).unwrap();

    let mut app = CommDeckApp::default();
    app.serial.form.path = path(&pair.a());
    let mut harness = Harness::new_ui_state(|ui, app: &mut CommDeckApp| app.ui(ui), app);
    harness.step();

    harness.get_by_label("Open").click();
    step_until(&mut harness, "the port to open", |app| {
        app.serial.state() == ConnectionState::Open
    });
    assert_eq!(commdeck_core::live_endpoint_threads(), 1);

    harness.state_mut().serial.send.text = "AT".to_owned();
    harness.step();
    harness.get_by_label("Send").click();
    step_until(&mut harness, "the line to be sent", |app| {
        app.serial
            .log
            .entries()
            .iter()
            .any(|e| e.direction == Direction::Tx)
    });
    assert_eq!(
        read_up_to(&mut other_end, 4, Duration::from_secs(2)).unwrap(),
        b"AT\r\n"
    );
    assert_eq!(
        harness.state().serial.send.history().collect::<Vec<_>>(),
        ["AT"]
    );

    other_end.write_all(b"OK\r\n").unwrap();
    step_until(&mut harness, "the reply", |app| {
        let rx: Vec<u8> = app
            .serial
            .log
            .entries()
            .iter()
            .filter(|e| e.direction == Direction::Rx)
            .flat_map(|e| e.data.iter().copied())
            .collect();
        rx == b"OK\r\n"
    });

    let saved = std::env::temp_dir().join(format!("commdeck-terminal-{}.log", std::process::id()));
    harness.state().serial.save_log_to(&saved).unwrap();
    let text = std::fs::read_to_string(&saved).unwrap();
    let _ = std::fs::remove_file(&saved);
    let lines: Vec<&str> = text.lines().collect();
    assert!(
        lines.first().is_some_and(|l| l.ends_with(r" TX AT\r\n")),
        "{text}"
    );
    assert!(lines.iter().skip(1).all(|l| l.contains(" RX ")), "{text}");

    drop(harness);
    assert_eq!(
        commdeck_core::live_endpoint_threads(),
        0,
        "dropping the app joins the endpoint thread"
    );
}

#[test]
fn a_missing_port_shows_the_backend_error_and_closes() {
    let _one = ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut app = CommDeckApp::default();
    app.serial.form.path = "/dev/commdeck-no-such-port".to_owned();
    let mut harness = Harness::new_ui_state(|ui, app: &mut CommDeckApp| app.ui(ui), app);
    harness.step();
    harness.get_by_label("Open").click();
    step_until(&mut harness, "the error", |app| {
        app.serial.state() == ConnectionState::Closed && app.serial.error().is_some()
    });
    harness.step();
    let error = harness
        .state()
        .serial
        .error()
        .unwrap_or_default()
        .to_owned();
    assert!(!error.is_empty());
    harness.get_by_label(&error);
    harness.get_by_label("Open");
}

/// Frame time with a full log (100 000 entries), text and hex; prints the numbers.
/// Run with `cargo test --release -p commdeck --test terminal -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement, not a check"]
fn frame_time_with_a_full_log() {
    use commdeck::log::{Entry, Rendering, TerminalLog};

    let mut app = CommDeckApp::default();
    for i in 0..TerminalLog::DEFAULT_CAPACITY {
        let direction = if i % 2 == 0 {
            Direction::Rx
        } else {
            Direction::Tx
        };
        let data = bytes::Bytes::from(format!(
            "line {i}: the quick brown fox jumps over the lazy dog\r\n"
        ));
        app.serial.log.push(Entry {
            wall: jiff::Timestamp::now(),
            direction,
            data,
            peer: None,
        });
    }
    let mut harness = Harness::new_ui_state(|ui, app: &mut CommDeckApp| app.ui(ui), app);
    for rendering in [Rendering::Text, Rendering::Hex] {
        harness.state_mut().serial.view.rendering = rendering;
        harness.step();
        let start = Instant::now();
        for _ in 0..20 {
            harness.step();
        }
        println!(
            "{rendering:?}: {:.2} ms per frame",
            start.elapsed().as_secs_f64() * 1000.0 / 20.0
        );
    }
}
