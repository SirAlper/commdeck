//! The Paho binding against a local `mosquitto` broker: the safe `Session` API and `MqttDriver`
//! through the endpoint runtime.

mod support;

use std::sync::Arc;
use std::time::{Duration, Instant};

use commdeck_core::{
    Command, Control, EndpointErrorKind, EndpointHandle, Event, Frame, MqttMeta, Qos, spawn,
};
use commdeck_mqtt::{ConnectOptions, ErrorKind, Message, MqttDriver, MqttSpec, PublishTo, Session};
use support::{Broker, free_port};

const WITHIN: Duration = Duration::from_secs(5);

fn options(broker: &Broker) -> ConnectOptions {
    ConnectOptions::new("127.0.0.1", broker.port())
}

/// The next message within 5 s.
fn next(session: &mut Session) -> Message {
    let deadline = Instant::now() + WITHIN;
    while Instant::now() < deadline {
        match session.try_receive(Duration::from_millis(100)) {
            Ok(Some(message)) => return message,
            Ok(None) => {}
            Err(error) => panic!("receiving failed: {error}"),
        }
    }
    panic!("no message within 5 s");
}

fn connect(broker: &Broker) -> Session {
    match Session::connect(&options(broker)) {
        Ok(session) => session,
        Err(error) => panic!("connecting failed: {error}"),
    }
}

#[test]
fn a_session_subscribes_publishes_and_receives() {
    let Some(broker) = Broker::start() else {
        return;
    };
    let mut session = connect(&broker);
    assert!(session.is_connected());
    assert!(session.client_id().starts_with("commdeck-"));
    session.subscribe("test/#", Qos::AtLeastOnce).unwrap();

    session
        .publish("test/a", b"\x00hello\xff", Qos::AtLeastOnce, false)
        .unwrap();
    let message = next(&mut session);
    assert_eq!(message.topic, "test/a");
    assert_eq!(message.payload, b"\x00hello\xff");
    assert_eq!(message.qos, Qos::AtLeastOnce);
    assert!(!message.retained);

    // A message from another client, at QoS 0.
    broker.publish("test/b", "from outside", &[]);
    let message = next(&mut session);
    assert_eq!(
        (message.topic.as_str(), message.payload.as_slice()),
        ("test/b", &b"from outside"[..])
    );
    assert_eq!(message.qos, Qos::AtMostOnce);

    session.unsubscribe("test/#").unwrap();
    session
        .publish("test/a", b"not delivered", Qos::AtLeastOnce, false)
        .unwrap();
    assert_eq!(
        session.try_receive(Duration::from_millis(300)).unwrap(),
        None
    );
    session.disconnect().unwrap();
    assert!(!session.is_connected());
}

#[test]
fn a_retained_message_arrives_on_subscribing() {
    let Some(broker) = Broker::start() else {
        return;
    };
    broker.publish("status/device", "online", &["-r", "-q", "1"]);
    let mut session = connect(&broker);
    session.subscribe("status/+", Qos::ExactlyOnce).unwrap();
    let message = next(&mut session);
    assert_eq!(message.payload, b"online");
    assert!(message.retained);
}

#[test]
fn invalid_arguments_are_refused_before_paho() {
    let Some(broker) = Broker::start() else {
        return;
    };
    let mut session = connect(&broker);
    for topic in ["", "a/+", "a/#"] {
        let error = session
            .publish(topic, b"x", Qos::AtMostOnce, false)
            .unwrap_err();
        assert_eq!(error.kind(), ErrorKind::InvalidArgument, "{topic:?}");
    }
    assert_eq!(
        session.subscribe("", Qos::AtMostOnce).unwrap_err().kind(),
        ErrorKind::InvalidArgument
    );
    let mut empty_host = options(&broker);
    empty_host.host = " ".into();
    assert_eq!(
        Session::connect(&empty_host).unwrap_err().kind(),
        ErrorKind::InvalidArgument
    );
}

#[test]
fn no_broker_is_a_connect_error() {
    let started = Instant::now();
    let error = Session::connect(&ConnectOptions::new("127.0.0.1", free_port())).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Connect, "{error}");
    assert!(error.message().contains("tcp://127.0.0.1:"), "{error}");
    assert!(
        started.elapsed() < WITHIN,
        "a refused connection should fail fast"
    );
}

#[test]
fn a_lost_connection_is_reported() {
    let Some(mut broker) = Broker::start() else {
        return;
    };
    let mut session = connect(&broker);
    session.subscribe("x", Qos::AtMostOnce).unwrap();
    broker.stop();
    let deadline = Instant::now() + WITHIN;
    let error = loop {
        match session.try_receive(Duration::from_millis(100)) {
            Err(error) => break error,
            Ok(_) => assert!(
                Instant::now() < deadline,
                "the lost connection was not reported"
            ),
        }
    };
    assert_eq!(error.kind(), ErrorKind::ConnectionLost, "{error}");
}

fn noop() -> commdeck_core::Waker {
    Arc::new(|| {})
}

/// Waits for the first event `pick` accepts, skipping others; fails after 5 s.
fn wait<T>(handle: &EndpointHandle, what: &str, mut pick: impl FnMut(&Event) -> Option<T>) -> T {
    let deadline = Instant::now() + WITHIN;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match handle.events().recv_timeout(left) {
            Ok(event) => {
                if let Some(found) = pick(&event) {
                    return found;
                }
            }
            Err(_) => panic!("no {what} within 5 s"),
        }
    }
}

fn rx(handle: &EndpointHandle) -> Frame {
    wait(handle, "Rx", |e| match e {
        Event::Rx(frame) => Some(frame.value.clone()),
        _ => None,
    })
}

#[test]
fn the_driver_publishes_receives_and_follows_controls() {
    let Some(mut broker) = Broker::start() else {
        return;
    };
    let mut spec = MqttSpec::new(options(&broker));
    spec.subscriptions.push(("in/#".into(), Qos::AtLeastOnce));
    let endpoint = spawn::<MqttDriver>(spec, noop());
    wait(&endpoint, "Opened", |e| {
        matches!(e, Event::Opened).then_some(())
    });

    let meta = MqttMeta {
        topic: "in/one".into(),
        qos: Qos::AtLeastOnce,
        retain: false,
    };
    endpoint
        .send(Command::Send(Frame::with_mqtt(meta.clone(), "ping")))
        .unwrap();
    let frame = rx(&endpoint);
    assert_eq!(frame.data.as_ref(), b"ping");
    assert_eq!(frame.mqtt, Some(meta));

    // A frame without a topic and no default topic: an error, and the endpoint stays open.
    endpoint.send(Command::Send(Frame::new("lost"))).unwrap();
    let error = wait(&endpoint, "an error", |e| match e {
        Event::Error(error) => Some(error.clone()),
        _ => None,
    });
    assert_eq!(error.kind, EndpointErrorKind::InvalidConfig);

    endpoint
        .send(Command::Control(Control::Subscribe {
            filter: "more".into(),
            qos: Qos::AtMostOnce,
        }))
        .unwrap();
    endpoint
        .send(Command::Control(Control::Unsubscribe("in/#".into())))
        .unwrap();
    let more = MqttMeta {
        topic: "more".into(),
        qos: Qos::AtMostOnce,
        retain: false,
    };
    let ignored = MqttMeta {
        topic: "in/two".into(),
        qos: Qos::AtMostOnce,
        retain: false,
    };
    endpoint
        .send(Command::Send(Frame::with_mqtt(ignored, "ignored")))
        .unwrap();
    endpoint
        .send(Command::Send(Frame::with_mqtt(more, "kept")))
        .unwrap();
    assert_eq!(rx(&endpoint).data.as_ref(), b"kept");

    broker.stop();
    let error = wait(&endpoint, "an error", |e| match e {
        Event::Error(error) => Some(error.clone()),
        _ => None,
    });
    assert_eq!(error.kind, EndpointErrorKind::Closed, "{error}");
    wait(&endpoint, "Closed", |e| {
        matches!(e, Event::Closed).then_some(())
    });
    endpoint.close_and_join();
}

#[test]
fn the_driver_publishes_lines_to_its_default_topic() {
    let Some(broker) = Broker::start() else {
        return;
    };
    let mut listener = connect(&broker);
    listener.subscribe("device/out", Qos::AtLeastOnce).unwrap();

    let mut spec = MqttSpec::new(options(&broker));
    spec.publish_to = Some(PublishTo {
        topic: "device/out".into(),
        qos: Qos::AtLeastOnce,
        retain: false,
    });
    spec.split_lines = true;
    let endpoint = spawn::<MqttDriver>(spec, noop());
    for chunk in ["temp=2", "1.5\r\nhum", "=40\n"] {
        endpoint.send(Command::Send(Frame::new(chunk))).unwrap();
    }
    assert_eq!(next(&mut listener).payload, b"temp=21.5");
    assert_eq!(next(&mut listener).payload, b"hum=40");
    endpoint.close_and_join();
}

#[test]
fn opening_without_a_broker_fails_and_closes() {
    let spec = MqttSpec::new(ConnectOptions::new("127.0.0.1", free_port()));
    let endpoint = spawn::<MqttDriver>(spec, noop());
    let error = wait(&endpoint, "an error", |e| match e {
        Event::Error(error) => Some(error.clone()),
        _ => None,
    });
    assert_eq!(error.kind, EndpointErrorKind::Io, "{error}");
    wait(&endpoint, "Closed", |e| {
        matches!(e, Event::Closed).then_some(())
    });
}
