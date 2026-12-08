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
}

impl Frame {
    /// A frame holding `data`, with no peer.
    pub fn new(data: impl Into<Bytes>) -> Self {
        Self {
            data: data.into(),
            peer: None,
        }
    }

    /// A frame holding `data`, to or from `peer`.
    pub fn with_peer(peer: SocketAddr, data: impl Into<Bytes>) -> Self {
        Self {
            data: data.into(),
            peer: Some(peer),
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
