//! A TCP server: one listener, any number of clients.

use std::io::Read;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::time::Duration;

use super::{IDLE, io_error, is_would_block, write_blocking};
use crate::{Driver, EndpointError, EndpointErrorKind, Event, Frame, Stamped, Status};

/// What a TCP server is opened with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TcpServerSpec {
    /// The local address to listen on; port 0 picks a free port (see [`Status::Bound`]).
    pub bind: SocketAddr,
}

/// A TCP server. `send` writes to `frame.peer`, or to every client when it is `None`.
#[derive(Debug)]
pub struct TcpServerDriver {
    listener: TcpListener,
    clients: Vec<(SocketAddr, TcpStream)>,
    bound: Option<SocketAddr>,
    buf: Vec<u8>,
}

impl Driver for TcpServerDriver {
    type Spec = TcpServerSpec;

    fn open(spec: TcpServerSpec) -> Result<Self, EndpointError> {
        let what = format!("listening on {}", spec.bind);
        let listener = TcpListener::bind(spec.bind).map_err(|e| io_error(&what, &e))?;
        listener
            .set_nonblocking(true)
            .map_err(|e| io_error(&what, &e))?;
        let bound = listener.local_addr().map_err(|e| io_error(&what, &e))?;
        tracing::info!(%bound, "TCP server listening");
        Ok(Self {
            listener,
            clients: Vec::new(),
            bound: Some(bound),
            buf: vec![0; 64 * 1024],
        })
    }

    fn poll(&mut self, budget: Duration, out: &mut Vec<Event>) -> Result<(), EndpointError> {
        if let Some(bound) = self.bound.take() {
            out.push(Event::Status(Status::Bound(bound)));
        }
        let before = out.len();
        loop {
            match self.listener.accept() {
                Ok((stream, peer)) => {
                    if let Err(error) = stream.set_nonblocking(true) {
                        tracing::warn!(%peer, %error, "dropping a client that cannot be made non-blocking");
                        continue;
                    }
                    let _ = stream.set_nodelay(true);
                    tracing::info!(%peer, "client connected");
                    out.push(Event::Status(Status::PeerConnected(peer)));
                    self.clients.push((peer, stream));
                }
                Err(error) if is_would_block(&error) => break,
                Err(error) => {
                    tracing::warn!(%error, "accept failed");
                    break;
                }
            }
        }
        let buf = &mut self.buf;
        self.clients.retain_mut(|(peer, stream)| {
            loop {
                match stream.read(buf) {
                    Ok(0) => {
                        tracing::info!(%peer, "client disconnected");
                        out.push(Event::Status(Status::PeerDisconnected(*peer)));
                        return false;
                    }
                    Ok(n) => out.push(Event::Rx(Stamped::now(Frame::with_peer(
                        *peer,
                        buf[..n].to_vec(),
                    )))),
                    Err(error) if is_would_block(&error) => return true,
                    Err(error) => {
                        tracing::info!(%peer, %error, "client dropped");
                        out.push(Event::Status(Status::PeerDisconnected(*peer)));
                        return false;
                    }
                }
            }
        });
        if out.len() == before {
            std::thread::sleep(IDLE.min(budget));
        }
        Ok(())
    }

    fn send(&mut self, frame: &Frame) -> Result<(), EndpointError> {
        match frame.peer {
            Some(peer) => {
                let Some((_, stream)) = self.clients.iter_mut().find(|(p, _)| *p == peer) else {
                    return Err(EndpointError::new(
                        EndpointErrorKind::NotFound,
                        format!("no client at {peer}"),
                    ));
                };
                write_blocking(stream, &frame.data)
                    .map_err(|e| io_error(&format!("sending to {peer}"), &e))
            }
            None => {
                if self.clients.is_empty() {
                    return Err(EndpointError::new(
                        EndpointErrorKind::NotFound,
                        "no client is connected",
                    ));
                }
                let mut first_error = None;
                for (peer, stream) in &mut self.clients {
                    if let Err(error) = write_blocking(stream, &frame.data) {
                        first_error
                            .get_or_insert_with(|| io_error(&format!("sending to {peer}"), &error));
                    }
                }
                first_error.map_or(Ok(()), Err)
            }
        }
    }
}
