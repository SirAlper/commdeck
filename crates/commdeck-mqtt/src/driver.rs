//! [`MqttDriver`]: an MQTT session as a `commdeck_core` endpoint.

use std::time::Duration;

use commdeck_core::{
    Control, Driver, EndpointError, EndpointErrorKind, Event, Frame, MqttMeta, Qos, Stamped,
};

use crate::session::check_publish_topic;
use crate::{ConnectOptions, ErrorKind, MqttError, Session};

/// Where frames without their own topic are published.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishTo {
    /// The topic.
    pub topic: String,
    /// The quality of service.
    pub qos: Qos,
    /// The retain flag.
    pub retain: bool,
}

/// What opening an MQTT endpoint needs: plain data, safe to move to the endpoint thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MqttSpec {
    /// The broker and the connection settings.
    pub connect: ConnectOptions,
    /// Topic filters subscribed to right after connecting.
    pub subscriptions: Vec<(String, Qos)>,
    /// The topic for frames that carry none (`Frame::mqtt` is `None`), as from a bridge.
    pub publish_to: Option<PublishTo>,
    /// Publish frames without their own topic one line at a time: data is held until a `\n`, and
    /// each line is published without its line ending. For devices that print lines.
    pub split_lines: bool,
}

impl MqttSpec {
    /// A spec that connects with `connect` and subscribes to nothing.
    pub fn new(connect: ConnectOptions) -> Self {
        Self {
            connect,
            subscriptions: Vec::new(),
            publish_to: None,
            split_lines: false,
        }
    }
}

/// An MQTT session driven on its own endpoint thread: the C++ objects are created, used and
/// dropped on that thread only (ADR-0001). Received messages become [`Event::Rx`] frames with
/// [`Frame::mqtt`] set.
#[derive(Debug)]
pub struct MqttDriver {
    session: Session,
    publish_to: Option<PublishTo>,
    split_lines: bool,
    /// The start of a line not ended yet (`split_lines`).
    pending: Vec<u8>,
}

/// The most messages one poll hands over, so that a busy topic cannot starve sending.
const MAX_MESSAGES_PER_POLL: usize = 256;

/// A line longer than this is published as it is, so that `pending` stays bounded.
const MAX_LINE: usize = 64 * 1024;

impl Driver for MqttDriver {
    type Spec = MqttSpec;

    fn open(spec: MqttSpec) -> Result<Self, EndpointError> {
        if let Some(target) = &spec.publish_to {
            check_publish_topic(&target.topic).map_err(endpoint_error)?;
        }
        let mut session = Session::connect(&spec.connect).map_err(endpoint_error)?;
        for (filter, qos) in &spec.subscriptions {
            session.subscribe(filter, *qos).map_err(endpoint_error)?;
        }
        Ok(MqttDriver {
            session,
            publish_to: spec.publish_to,
            split_lines: spec.split_lines,
            pending: Vec::new(),
        })
    }

    /// Waits up to `budget` for a message, then takes whatever else has already arrived.
    fn poll(&mut self, budget: Duration, out: &mut Vec<Event>) -> Result<(), EndpointError> {
        let mut wait = budget;
        for _ in 0..MAX_MESSAGES_PER_POLL {
            let Some(message) = self.session.try_receive(wait).map_err(endpoint_error)? else {
                break;
            };
            let meta = MqttMeta {
                topic: message.topic,
                qos: message.qos,
                retain: message.retained,
            };
            out.push(Event::Rx(Stamped::now(Frame::with_mqtt(
                meta,
                message.payload,
            ))));
            wait = Duration::ZERO;
        }
        Ok(())
    }

    fn send(&mut self, frame: &Frame) -> Result<(), EndpointError> {
        if let Some(meta) = &frame.mqtt {
            return self
                .session
                .publish(&meta.topic, &frame.data, meta.qos, meta.retain)
                .map_err(endpoint_error);
        }
        let Some(target) = self.publish_to.clone() else {
            return Err(EndpointError::new(
                EndpointErrorKind::InvalidConfig,
                "no topic to publish to: the frame has none and the endpoint has no default",
            ));
        };
        if !self.split_lines {
            return self
                .session
                .publish(&target.topic, &frame.data, target.qos, target.retain)
                .map_err(endpoint_error);
        }
        self.pending.extend_from_slice(&frame.data);
        for line in take_lines(&mut self.pending, MAX_LINE) {
            self.session
                .publish(&target.topic, &line, target.qos, target.retain)
                .map_err(endpoint_error)?;
        }
        Ok(())
    }

    fn control(&mut self, control: Control) -> Result<(), EndpointError> {
        match control {
            Control::Subscribe { filter, qos } => {
                self.session.subscribe(&filter, qos).map_err(endpoint_error)
            }
            Control::Unsubscribe(filter) => {
                self.session.unsubscribe(&filter).map_err(endpoint_error)
            }
            other => Err(EndpointError::new(
                EndpointErrorKind::Unsupported,
                format!("{other:?} is not supported by an MQTT endpoint"),
            )),
        }
    }
}

/// Removes every complete line from `pending` and returns them without their line ending (`\n`
/// or `\r\n`); empty lines are dropped. If what is left is longer than `max`, it is returned too.
fn take_lines(pending: &mut Vec<u8>, max: usize) -> Vec<Vec<u8>> {
    let mut lines = Vec::new();
    while let Some(end) = pending.iter().position(|&b| b == b'\n') {
        let mut line: Vec<u8> = pending.drain(..=end).collect();
        line.pop();
        if line.last() == Some(&b'\r') {
            line.pop();
        }
        if !line.is_empty() {
            lines.push(line);
        }
    }
    if pending.len() > max {
        lines.push(std::mem::take(pending));
    }
    lines
}

/// Keeps the text; a lost connection closes the endpoint.
fn endpoint_error(error: MqttError) -> EndpointError {
    let kind = match error.kind() {
        ErrorKind::Connect => EndpointErrorKind::Io,
        ErrorKind::ConnectionLost => EndpointErrorKind::Closed,
        ErrorKind::InvalidArgument => EndpointErrorKind::InvalidConfig,
        ErrorKind::Rejected | ErrorKind::Backend => EndpointErrorKind::Backend,
    };
    EndpointError::new(kind, error.message())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_split_and_trimmed() {
        let mut pending = b"one\r\ntwo\n\nthr".to_vec();
        assert_eq!(
            take_lines(&mut pending, 100),
            vec![b"one".to_vec(), b"two".to_vec()]
        );
        assert_eq!(pending, b"thr");
        pending.extend_from_slice(b"ee\n");
        assert_eq!(take_lines(&mut pending, 100), vec![b"three".to_vec()]);
        assert!(pending.is_empty());
    }

    #[test]
    fn a_long_unfinished_line_is_flushed() {
        let mut pending = vec![b'x'; 11];
        assert_eq!(take_lines(&mut pending, 10), vec![vec![b'x'; 11]]);
        assert!(pending.is_empty());
    }

    #[test]
    fn errors_keep_their_text_and_a_lost_connection_closes() {
        let lost = endpoint_error(MqttError::new(ErrorKind::ConnectionLost, "gone"));
        assert_eq!(lost, EndpointError::new(EndpointErrorKind::Closed, "gone"));
        let bad = endpoint_error(MqttError::new(ErrorKind::InvalidArgument, "bad"));
        assert_eq!(bad.kind, EndpointErrorKind::InvalidConfig);
    }
}
