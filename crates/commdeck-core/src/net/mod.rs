//! Network drivers on `std::net`: a TCP server with many clients, a TCP client and a UDP
//! socket. Peers travel in [`Frame::peer`](crate::Frame::peer); binds and peer changes are
//! reported as [`Status`](crate::Status) events.

mod tcp_client;
mod tcp_server;
mod udp;

use std::io;

pub use tcp_client::{TcpClientDriver, TcpClientSpec};
pub use tcp_server::{TcpServerDriver, TcpServerSpec};
pub use udp::{UdpDriver, UdpSpec};

use crate::{EndpointError, EndpointErrorKind};

/// How long a poll that found nothing waits before the next look (non-blocking sockets).
const IDLE: std::time::Duration = std::time::Duration::from_millis(5);

/// An I/O error as an endpoint error, with `what` in front of the system's text.
fn io_error(what: &str, error: &io::Error) -> EndpointError {
    let kind = match error.kind() {
        io::ErrorKind::NotFound => EndpointErrorKind::NotFound,
        io::ErrorKind::InvalidInput => EndpointErrorKind::InvalidConfig,
        _ => EndpointErrorKind::Io,
    };
    EndpointError::new(kind, format!("{what}: {error}"))
}

/// Whether a read error only means "nothing yet".
fn is_would_block(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut | io::ErrorKind::Interrupted
    )
}

/// Writes all of `data` to a non-blocking stream, blocking (up to 2 s) while it does.
fn write_blocking(stream: &mut std::net::TcpStream, data: &[u8]) -> io::Result<()> {
    use std::io::Write as _;
    stream.set_nonblocking(false)?;
    stream.set_write_timeout(Some(std::time::Duration::from_secs(2)))?;
    let result = stream.write_all(data);
    stream.set_nonblocking(true)?;
    result
}
