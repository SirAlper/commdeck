//! A TCP client.

use std::io::{Read, Write as _};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::Duration;

use super::{io_error, is_would_block};
use crate::{Driver, EndpointError, EndpointErrorKind, Event, Frame, Stamped, Status};

/// What a TCP client is opened with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TcpClientSpec {
    /// `host:port`; a name is resolved on the endpoint thread.
    pub remote: String,
    /// How long each connection attempt may take.
    pub connect_timeout: Duration,
}

impl TcpClientSpec {
    /// A client for `remote` with a 5 s connection timeout.
    pub fn new(remote: impl Into<String>) -> Self {
        Self {
            remote: remote.into(),
            connect_timeout: Duration::from_secs(5),
        }
    }
}

/// A TCP client. The peer closing the connection ends the endpoint with an error of kind
/// [`EndpointErrorKind::Closed`].
#[derive(Debug)]
pub struct TcpClientDriver {
    stream: TcpStream,
    peer: SocketAddr,
    reported: bool,
    buf: Vec<u8>,
}

impl Driver for TcpClientDriver {
    type Spec = TcpClientSpec;

    fn open(spec: TcpClientSpec) -> Result<Self, EndpointError> {
        let what = format!("connecting to {}", spec.remote);
        let addrs: Vec<SocketAddr> = spec
            .remote
            .to_socket_addrs()
            .map_err(|e| io_error(&what, &e))?
            .collect();
        let mut last = None;
        for addr in addrs {
            match TcpStream::connect_timeout(&addr, spec.connect_timeout) {
                Ok(stream) => {
                    stream
                        .set_read_timeout(Some(crate::POLL_BUDGET))
                        .map_err(|e| io_error(&what, &e))?;
                    let _ = stream.set_nodelay(true);
                    tracing::info!(peer = %addr, "TCP client connected");
                    return Ok(Self {
                        stream,
                        peer: addr,
                        reported: false,
                        buf: vec![0; 64 * 1024],
                    });
                }
                Err(error) => last = Some(error),
            }
        }
        Err(match last {
            Some(error) => io_error(&what, &error),
            None => EndpointError::new(
                EndpointErrorKind::InvalidConfig,
                format!("{what}: no address"),
            ),
        })
    }

    fn poll(&mut self, _budget: Duration, out: &mut Vec<Event>) -> Result<(), EndpointError> {
        if !self.reported {
            self.reported = true;
            out.push(Event::Status(Status::PeerConnected(self.peer)));
        }
        match self.stream.read(&mut self.buf) {
            Ok(0) => Err(EndpointError::new(
                EndpointErrorKind::Closed,
                format!("{} closed the connection", self.peer),
            )),
            Ok(n) => {
                out.push(Event::Rx(Stamped::now(Frame::with_peer(
                    self.peer,
                    self.buf[..n].to_vec(),
                ))));
                Ok(())
            }
            Err(error) if is_would_block(&error) => Ok(()),
            Err(error) => Err(io_error(&format!("reading from {}", self.peer), &error)),
        }
    }

    fn send(&mut self, frame: &Frame) -> Result<(), EndpointError> {
        self.stream
            .write_all(&frame.data)
            .map_err(|e| io_error(&format!("sending to {}", self.peer), &e))
    }
}
