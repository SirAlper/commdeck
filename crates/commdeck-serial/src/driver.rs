//! [`SerialDriver`]: a serial port as a `commdeck_core` endpoint.

use std::time::Duration;

use commdeck_core::{Driver, EndpointError, EndpointErrorKind, Event, Frame, Stamped};

use crate::{Backend, ErrorKind, SerialConfig, SerialError, SerialPort};

/// What opening a serial endpoint needs: plain data, safe to move to the endpoint thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SerialSpec {
    /// The port and its settings.
    pub config: SerialConfig,
    /// Which implementation to use.
    pub backend: Backend,
}

/// A serial port driven on its own endpoint thread. With the `fb` backend the C++ object is
/// created, used and dropped on that thread only (ADR-0001).
#[derive(Debug)]
pub struct SerialDriver {
    port: SerialPort,
    buf: Vec<u8>,
}

/// The most bytes one poll reads.
const READ_CHUNK: usize = 4096;

impl Driver for SerialDriver {
    type Spec = SerialSpec;

    fn open(spec: SerialSpec) -> Result<Self, EndpointError> {
        let port = SerialPort::open_with(spec.backend, &spec.config).map_err(endpoint_error)?;
        Ok(SerialDriver {
            port,
            buf: vec![0; READ_CHUNK],
        })
    }

    /// Reads once; the port's read timeout (20 ms by default) bounds the wait, not `budget`.
    fn poll(&mut self, _budget: Duration, out: &mut Vec<Event>) -> Result<(), EndpointError> {
        let n = self.port.read(&mut self.buf).map_err(endpoint_error)?;
        if n > 0 {
            out.push(Event::Rx(Stamped::now(Frame::new(self.buf[..n].to_vec()))));
        }
        Ok(())
    }

    fn send(&mut self, frame: &Frame) -> Result<(), EndpointError> {
        self.port.write_all(&frame.data).map_err(endpoint_error)
    }
}

/// Keeps the kind and the backend's text.
fn endpoint_error(error: SerialError) -> EndpointError {
    let kind = match error.kind() {
        ErrorKind::NotFound => EndpointErrorKind::NotFound,
        ErrorKind::Io => EndpointErrorKind::Io,
        ErrorKind::InvalidConfig => EndpointErrorKind::InvalidConfig,
        ErrorKind::Backend => EndpointErrorKind::Backend,
    };
    EndpointError::new(kind, error.message())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_keep_their_kind_and_text() {
        for (kind, expected) in [
            (ErrorKind::NotFound, EndpointErrorKind::NotFound),
            (ErrorKind::Io, EndpointErrorKind::Io),
            (ErrorKind::InvalidConfig, EndpointErrorKind::InvalidConfig),
            (ErrorKind::Backend, EndpointErrorKind::Backend),
        ] {
            let error = endpoint_error(SerialError::new(kind, "text"));
            assert_eq!(error, EndpointError::new(expected, "text"));
        }
    }
}
