//! Errors of the MQTT API.

/// What kind of failure an [`MqttError`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ErrorKind {
    /// The broker could not be reached or refused the connection.
    Connect,
    /// The connection to the broker was lost.
    ConnectionLost,
    /// An argument is invalid (an empty topic, a wildcard in a topic to publish to).
    InvalidArgument,
    /// The broker or the library refused an operation.
    Rejected,
    /// The binding failed in a way that is not a C++ exception (a bug in ferrobridge or here).
    Backend,
}

/// An error of an MQTT operation. The message is the library's own text: the C++ item and the
/// exception's `what()`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct MqttError {
    kind: ErrorKind,
    message: String,
}

impl MqttError {
    /// An error of `kind` with `message`.
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    /// What kind of failure this is.
    pub fn kind(&self) -> ErrorKind {
        self.kind
    }

    /// The description of the failure.
    pub fn message(&self) -> &str {
        &self.message
    }
}

/// The result of an MQTT operation.
pub type Result<T> = std::result::Result<T, MqttError>;
