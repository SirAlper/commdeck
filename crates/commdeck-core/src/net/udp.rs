//! A UDP socket.

use std::net::{SocketAddr, UdpSocket};
use std::time::Duration;

use super::{io_error, is_would_block};
use crate::{Driver, EndpointError, EndpointErrorKind, Event, Frame, Stamped, Status};

/// What a UDP socket is opened with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UdpSpec {
    /// The local address; port 0 picks a free port (see [`Status::Bound`]).
    pub bind: SocketAddr,
    /// Where frames without a peer go.
    pub default_peer: Option<SocketAddr>,
}

/// A UDP socket. Received datagrams carry their sender; `send` goes to `frame.peer`, else
/// to the default peer.
#[derive(Debug)]
pub struct UdpDriver {
    socket: UdpSocket,
    default_peer: Option<SocketAddr>,
    reported: bool,
    buf: Vec<u8>,
}

impl Driver for UdpDriver {
    type Spec = UdpSpec;

    fn open(spec: UdpSpec) -> Result<Self, EndpointError> {
        let what = format!("binding UDP {}", spec.bind);
        let socket = UdpSocket::bind(spec.bind).map_err(|e| io_error(&what, &e))?;
        socket
            .set_read_timeout(Some(crate::POLL_BUDGET))
            .map_err(|e| io_error(&what, &e))?;
        tracing::info!(bind = %spec.bind, "UDP socket bound");
        Ok(Self {
            socket,
            default_peer: spec.default_peer,
            reported: false,
            buf: vec![0; 64 * 1024],
        })
    }

    fn poll(&mut self, _budget: Duration, out: &mut Vec<Event>) -> Result<(), EndpointError> {
        if !self.reported {
            self.reported = true;
            let bound = self
                .socket
                .local_addr()
                .map_err(|e| io_error("reading the UDP address", &e))?;
            out.push(Event::Status(Status::Bound(bound)));
        }
        match self.socket.recv_from(&mut self.buf) {
            Ok((n, from)) => out.push(Event::Rx(Stamped::now(Frame::with_peer(
                from,
                self.buf[..n].to_vec(),
            )))),
            Err(error) if is_would_block(&error) => {}
            // An ICMP "port unreachable" for an earlier datagram; the socket is fine.
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::ConnectionRefused | std::io::ErrorKind::ConnectionReset
                ) => {}
            Err(error) => return Err(io_error("receiving UDP", &error)),
        }
        Ok(())
    }

    fn send(&mut self, frame: &Frame) -> Result<(), EndpointError> {
        let Some(peer) = frame.peer.or(self.default_peer) else {
            return Err(EndpointError::new(
                EndpointErrorKind::InvalidConfig,
                "no destination: set a remote address or pick a peer",
            ));
        };
        let sent = self
            .socket
            .send_to(&frame.data, peer)
            .map_err(|e| io_error(&format!("sending to {peer}"), &e))?;
        if sent < frame.data.len() {
            return Err(EndpointError::new(
                EndpointErrorKind::Io,
                format!(
                    "sending to {peer}: only {sent} of {} bytes went out",
                    frame.data.len()
                ),
            ));
        }
        Ok(())
    }
}
