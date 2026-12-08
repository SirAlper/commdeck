//! End to end: the MQTT module, driven through its UI, against a local `mosquitto` and its command
//! line clients.

#[path = "../../commdeck-mqtt/tests/support/mod.rs"]
mod support;

use std::time::{Duration, Instant};

use commdeck::CommDeckApp;
use commdeck::app::Module;
use commdeck::log::Direction;
use commdeck::terminal::ConnectionState;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use support::Broker;

fn harness(broker: &Broker) -> Harness<'static, CommDeckApp> {
    let mut app = CommDeckApp {
        module: Module::Mqtt,
        ..CommDeckApp::default()
    };
    app.mqtt.form.port = broker.port().to_string();
    let mut harness = Harness::new_ui_state(|ui, app: &mut CommDeckApp| app.ui(ui), app);
    harness.step();
    harness
}

/// Steps the UI until `done` holds, or fails after 5 s.
fn step_until<T>(
    harness: &mut Harness<'_, CommDeckApp>,
    what: &str,
    done: impl Fn(&CommDeckApp) -> Option<T>,
) -> T {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(found) = done(harness.state()) {
            return found;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for {what}: {:?}",
            harness.state().mqtt
        );
        harness.step();
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn connect(harness: &mut Harness<'_, CommDeckApp>) {
    harness.get_by_label("Connect").click();
    harness.step();
    step_until(harness, "the connection", |app| {
        (app.mqtt.state() == ConnectionState::Open).then_some(())
    });
}

#[test]
fn a_message_published_from_the_ui_reaches_mosquitto_sub() {
    let Some(broker) = Broker::start() else {
        return;
    };
    let mut harness = harness(&broker);
    connect(&mut harness);

    let app = harness.state_mut();
    app.mqtt.topic = "commdeck/out".into();
    // Retained, so that mosquitto_sub gets it whenever it has subscribed.
    app.mqtt.retain = true;
    app.mqtt.send.text = "hello broker".into();
    harness.step();
    harness.get_by_label("Send").click();
    harness.step();
    step_until(&mut harness, "the published message", |app| {
        app.mqtt
            .entries()
            .iter()
            .any(|e| e.direction == Direction::Tx)
            .then_some(())
    });

    let subscriber = broker.subscriber("commdeck/out", 1);
    assert_eq!(subscriber.lines(), vec!["hello broker".to_owned()]);
}

#[test]
fn a_message_from_mosquitto_pub_shows_in_the_view() {
    let Some(broker) = Broker::start() else {
        return;
    };
    let mut harness = harness(&broker);
    harness.state_mut().mqtt.new_filter = "sensors/#".into();
    // The broker delivers at the lower of the subscription's and the publisher's QoS.
    harness.state_mut().mqtt.new_qos = commdeck_core::Qos::AtLeastOnce;
    harness.step();
    harness.get_by_label("Add").click();
    harness.step();
    assert_eq!(harness.state().mqtt.subscriptions.len(), 1);
    connect(&mut harness);

    // Subscribing happens while connecting; the broker has the subscription once Opened.
    broker.publish("sensors/room1/temp", "21.5", &["-q", "1"]);
    let entry = step_until(&mut harness, "the message", |app| {
        app.mqtt
            .entries()
            .iter()
            .find(|e| e.direction == Direction::Rx)
            .cloned()
    });
    assert_eq!(entry.topic, "sensors/room1/temp");
    assert_eq!(entry.payload.as_ref(), b"21.5");
    harness.step();
    assert!(
        harness
            .query_by_label_contains("sensors/room1/temp [QoS 1] 21.5")
            .is_some()
    );

    // A subscription added while connected is made at once.
    harness.state_mut().mqtt.new_filter = "alerts".into();
    harness.step();
    harness.get_by_label("Add").click();
    harness.step();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        broker.publish("alerts", "fire", &[]);
        harness.step();
        let got = harness
            .state()
            .mqtt
            .entries()
            .iter()
            .any(|e| e.topic == "alerts");
        if got {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the new subscription received nothing"
        );
        std::thread::sleep(Duration::from_millis(100));
    }

    harness.get_by_label("Disconnect").click();
    harness.step();
    assert_eq!(harness.state().mqtt.state(), ConnectionState::Closed);
}

#[test]
fn a_broker_that_is_not_there_shows_the_error() {
    let mut app = CommDeckApp {
        module: Module::Mqtt,
        ..CommDeckApp::default()
    };
    app.mqtt.form.port = support::free_port().to_string();
    let mut harness = Harness::new_ui_state(|ui, app: &mut CommDeckApp| app.ui(ui), app);
    harness.step();
    harness.get_by_label("Connect").click();
    harness.step();
    let error = step_until(&mut harness, "the error", |app| {
        app.mqtt.error().map(str::to_owned)
    });
    assert!(
        error.contains("cannot connect to tcp://127.0.0.1:"),
        "{error}"
    );
    step_until(&mut harness, "closed", |app| {
        (app.mqtt.state() == ConnectionState::Closed).then_some(())
    });
}
