//! Errors of the serial API.

/// What kind of failure a [`SerialError`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ErrorKind {
    /// The port does not exist.
    NotFound,
    /// The operating system reported an I/O error, or a write timed out.
    Io,
    /// The backend does not support a setting of the [`SerialConfig`](crate::SerialConfig).
    InvalidConfig,
    /// The backend failed in a way that is not an I/O error (for `fb`: a ferrobridge error that is
    /// not a C++ exception).
    Backend,
}

/// An error of a serial port operation. The message is the backend's own text: for the `fb`
/// backend, the C++ item and the exception's `what()`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct SerialError {
    kind: ErrorKind,
    message: String,
}

impl SerialError {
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

    /// The backend's description of the failure.
    pub fn message(&self) -> &str {
        &self.message
    }
}

/// The result of a serial port operation.
pub type Result<T> = std::result::Result<T, SerialError>;
