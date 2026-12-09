//! Data moving through endpoints.

use std::net::SocketAddr;
use std::time::Instant;

use bytes::Bytes;

/// A chunk of data received from or sent to an endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// The bytes.
    pub data: Bytes,
    /// For network endpoints: who sent it, or who it goes to (`None`: the endpoint's
    /// default, e.g. every client of a server).
    pub peer: Option<SocketAddr>,
    /// For MQTT endpoints: the topic it came from or goes to, with its QoS and retain flag
    /// (`None`: the endpoint's default topic).
    pub mqtt: Option<MqttMeta>,
}

/// An MQTT quality of service level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub enum Qos {
    /// 0: at most once.
    #[default]
    AtMostOnce,
    /// 1: at least once.
    AtLeastOnce,
    /// 2: exactly once.
    ExactlyOnce,
}

impl Qos {
    /// All levels, from 0 to 2.
    pub const ALL: [Qos; 3] = [Qos::AtMostOnce, Qos::AtLeastOnce, Qos::ExactlyOnce];

    /// The level's number (0, 1 or 2).
    pub fn level(self) -> u8 {
        match self {
            Qos::AtMostOnce => 0,
            Qos::AtLeastOnce => 1,
            Qos::ExactlyOnce => 2,
        }
    }

    /// The level for `level`, or `None` if it is not 0, 1 or 2.
    pub fn from_level(level: u8) -> Option<Qos> {
        Qos::ALL.get(usize::from(level)).copied()
    }
}

/// The MQTT details of a [`Frame`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MqttMeta {
    /// The topic (a received message's topic, or the topic to publish to).
    pub topic: String,
    /// The quality of service.
    pub qos: Qos,
    /// The retain flag: set by the publisher, or on a retained message the broker delivers.
    pub retain: bool,
}

impl Frame {
    /// A frame holding `data`, with no peer.
    pub fn new(data: impl Into<Bytes>) -> Self {
        Self {
            data: data.into(),
            peer: None,
            mqtt: None,
        }
    }

    /// A frame holding `data`, to or from `peer`.
    pub fn with_peer(peer: SocketAddr, data: impl Into<Bytes>) -> Self {
        Self {
            data: data.into(),
            peer: Some(peer),
            mqtt: None,
        }
    }

    /// A frame holding `data`, from or to an MQTT topic.
    pub fn with_mqtt(meta: MqttMeta, data: impl Into<Bytes>) -> Self {
        Self {
            data: data.into(),
            peer: None,
            mqtt: Some(meta),
        }
    }
}

/// A value with the moment it happened: wall-clock time for logs, monotonic time for intervals.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stamped<T> {
    /// Wall-clock time (UTC).
    pub wall: jiff::Timestamp,
    /// Monotonic time.
    pub mono: Instant,
    /// The value.
    pub value: T,
}

impl<T> Stamped<T> {
    /// `value`, stamped now.
    pub fn now(value: T) -> Self {
        Self {
            wall: jiff::Timestamp::now(),
            mono: Instant::now(),
            value,
        }
    }
}
