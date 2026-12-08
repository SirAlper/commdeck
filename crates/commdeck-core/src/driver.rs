//! The driver contract and the messages between an endpoint and its users.

use std::time::Duration;

use crate::{Frame, Qos, Stamped};

/// Something an endpoint user asks of the endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Send this frame.
    Send(Frame),
    /// Change a line or setting of the endpoint.
    Control(Control),
    /// Close the endpoint and end its thread.
    Close,
}

/// Endpoint-specific controls. A driver that does not support one answers
/// [`EndpointErrorKind::Unsupported`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Control {
    /// Set the serial DTR line.
    Dtr(bool),
    /// Set the serial RTS line.
    Rts(bool),
    /// Subscribe an MQTT endpoint to a topic filter.
    Subscribe {
        /// The topic filter (wildcards `+` and `#` allowed).
        filter: String,
        /// The highest QoS to receive with.
        qos: Qos,
    },
    /// Unsubscribe an MQTT endpoint from a topic filter.
    Unsubscribe(String),
}

/// Something that happened at an endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The endpoint opened.
    Opened,
    /// Data arrived.
    Rx(Stamped<Frame>),
    /// Data was sent.
    Tx(Stamped<Frame>),
    /// A change of state that is not data.
    Status(Status),
    /// An operation failed. After an error from opening or reading, [`Event::Closed`] follows.
    Error(EndpointError),
    /// The endpoint closed; no event follows.
    Closed,
}

/// State changes reported by the runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// The user did not keep up: this many of the oldest events were dropped.
    Dropped(u64),
    /// A network endpoint is bound to this local address (the real port when 0 was asked).
    Bound(std::net::SocketAddr),
    /// A peer connected (a TCP server's client).
    PeerConnected(std::net::SocketAddr),
    /// A peer disconnected.
    PeerDisconnected(std::net::SocketAddr),
}

/// What kind of failure an [`EndpointError`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EndpointErrorKind {
    /// The device or address does not exist.
    NotFound,
    /// An I/O error.
    Io,
    /// A setting is invalid or not supported by the backend.
    InvalidConfig,
    /// The endpoint is closed.
    Closed,
    /// The command or control is not supported by this endpoint.
    Unsupported,
    /// The backend failed in a way that is not an I/O error.
    Backend,
    /// The driver panicked; the endpoint was closed.
    Crashed,
}

/// An endpoint error: a kind and the backend's text.
#[derive(Debug, Clone, PartialEq, Eq, Hash, thiserror::Error)]
#[error("{message}")]
pub struct EndpointError {
    /// What kind of failure this is.
    pub kind: EndpointErrorKind,
    /// The backend's description.
    pub message: String,
}

impl EndpointError {
    /// An error of `kind` with `message`.
    pub fn new(kind: EndpointErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
}

/// An endpoint implementation. Not `Send`: [`spawn`](crate::spawn) creates it with
/// [`Driver::open`] on the endpoint's own thread, and it is used and dropped there (ADR-0001).
pub trait Driver: Sized {
    /// Everything needed to open the endpoint: plain data that crosses threads.
    type Spec: Send + 'static;

    /// Opens the endpoint.
    ///
    /// # Errors
    ///
    /// If the endpoint cannot be opened; the endpoint then closes.
    fn open(spec: Self::Spec) -> Result<Self, EndpointError>;

    /// Waits at most about `budget` for something to happen and pushes the events to `out`
    /// (usually [`Event::Rx`]).
    ///
    /// # Errors
    ///
    /// A failure that ends the endpoint (the device is gone, the connection broke).
    fn poll(&mut self, budget: Duration, out: &mut Vec<Event>) -> Result<(), EndpointError>;

    /// Sends a frame.
    ///
    /// # Errors
    ///
    /// If it could not be sent; the endpoint stays open.
    fn send(&mut self, frame: &Frame) -> Result<(), EndpointError>;

    /// Applies a control.
    ///
    /// # Errors
    ///
    /// [`EndpointErrorKind::Unsupported`] if the endpoint has no such control.
    fn control(&mut self, control: Control) -> Result<(), EndpointError> {
        Err(EndpointError::new(
            EndpointErrorKind::Unsupported,
            format!("{control:?} is not supported"),
        ))
    }
}
