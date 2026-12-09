//! The network drivers over loopback, through the endpoint runtime.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::Arc;
use std::time::{Duration, Instant};

use commdeck_core::net::{
    TcpClientDriver, TcpClientSpec, TcpServerDriver, TcpServerSpec, UdpDriver, UdpSpec,
};
use commdeck_core::{Command, EndpointErrorKind, EndpointHandle, Event, Frame, Status, spawn};

const WITHIN: Duration = Duration::from_secs(5);

fn any_port() -> SocketAddr {
    SocketAddr::from((Ipv4Addr::LOCALHOST, 0))
}

/// Waits for the first event `pick` accepts, skipping others; fails after 5 s.
fn wait<T>(handle: &EndpointHandle, what: &str, mut pick: impl FnMut(&Event) -> Option<T>) -> T {
    let deadline = Instant::now() + WITHIN;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match handle.events().recv_timeout(left) {
            Ok(event) => {
                if let Some(found) = pick(&event) {
                    return found;
                }
            }
            Err(_) => panic!("no {what} within 5 s"),
        }
    }
}

fn bound(handle: &EndpointHandle) -> SocketAddr {
    wait(handle, "Bound", |e| match e {
        Event::Status(Status::Bound(addr)) => Some(*addr),
        _ => None,
    })
}

fn connected(handle: &EndpointHandle) -> SocketAddr {
    wait(handle, "PeerConnected", |e| match e {
        Event::Status(Status::PeerConnected(peer)) => Some(*peer),
        _ => None,
    })
}

fn error(handle: &EndpointHandle) -> commdeck_core::EndpointError {
    wait(handle, "an error", |e| match e {
        Event::Error(error) => Some(error.clone()),
        _ => None,
    })
}

/// Collects received bytes (from `peer`, if given) until `len` have arrived.
fn received(handle: &EndpointHandle, peer: Option<SocketAddr>, len: usize) -> Vec<u8> {
    let mut data = Vec::new();
    while data.len() < len {
        data.extend(wait(handle, "Rx", |e| match e {
            Event::Rx(chunk) if peer.is_none() || chunk.value.peer == peer => {
                Some(chunk.value.data.to_vec())
            }
            _ => None,
        }));
    }
    data
}

fn read_exact(stream: &mut TcpStream, len: usize) -> Vec<u8> {
    let mut buf = vec![0; len];
    if let Err(error) = stream
        .set_read_timeout(Some(WITHIN))
        .and_then(|()| stream.read_exact(&mut buf))
    {
        panic!("reading {len} bytes: {error}");
    }
    buf
}

fn noop() -> commdeck_core::Waker {
    Arc::new(|| {})
}

#[test]
fn a_server_serves_many_clients() {
    let server = spawn::<TcpServerDriver>(TcpServerSpec { bind: any_port() }, noop());
    let addr = bound(&server);
    assert_ne!(addr.port(), 0);

    let mut one = TcpStream::connect(addr).unwrap();
    let one_addr = connected(&server);
    assert_eq!(one_addr, one.local_addr().unwrap());
    let mut two = TcpStream::connect(addr).unwrap();
    let two_addr = connected(&server);

    one.write_all(b"from one").unwrap();
    assert_eq!(received(&server, Some(one_addr), 8), b"from one");
    two.write_all(b"from two").unwrap();
    assert_eq!(received(&server, Some(two_addr), 8), b"from two");

    server.send(Command::Send(Frame::new(&b"all"[..]))).unwrap();
    assert_eq!(read_exact(&mut one, 3), b"all");
    assert_eq!(read_exact(&mut two, 3), b"all");

    server
        .send(Command::Send(Frame::with_peer(two_addr, &b"two only"[..])))
        .unwrap();
    assert_eq!(read_exact(&mut two, 8), b"two only");
    one.set_read_timeout(Some(Duration::from_millis(100)))
        .unwrap();
    assert!(
        one.read(&mut [0; 8]).is_err(),
        "nothing for the first client"
    );

    let unknown: SocketAddr = "127.0.0.1:1".parse().unwrap();
    server
        .send(Command::Send(Frame::with_peer(unknown, &b"x"[..])))
        .unwrap();
    assert_eq!(error(&server).kind, EndpointErrorKind::NotFound);

    drop(one);
    let gone = wait(&server, "the disconnect", |e| match e {
        Event::Status(Status::PeerDisconnected(peer)) => Some(*peer),
        _ => None,
    });
    assert_eq!(gone, one_addr);

    two.write_all(b"still here").unwrap();
    assert_eq!(received(&server, Some(two_addr), 10), b"still here");

    server.close_and_join();
    TcpListener::bind(addr).expect("the port is free after the server closes");
}

#[test]
fn a_server_on_a_used_port_fails_with_io() {
    let taken = TcpListener::bind(any_port()).unwrap();
    let spec = TcpServerSpec {
        bind: taken.local_addr().unwrap(),
    };
    let server = spawn::<TcpServerDriver>(spec, noop());
    assert_eq!(error(&server).kind, EndpointErrorKind::Io);
    wait(&server, "Closed", |e| {
        matches!(e, Event::Closed).then_some(())
    });
}

#[test]
fn a_client_talks_to_a_server_and_sees_it_close() {
    let listener = TcpListener::bind(any_port()).unwrap();
    let addr = listener.local_addr().unwrap();
    let client = spawn::<TcpClientDriver>(TcpClientSpec::new(addr.to_string()), noop());
    let (mut accepted, _) = listener.accept().unwrap();
    wait(&client, "Opened", |e| {
        matches!(e, Event::Opened).then_some(())
    });
    assert_eq!(connected(&client), addr);

    client
        .send(Command::Send(Frame::new(&b"hello"[..])))
        .unwrap();
    assert_eq!(read_exact(&mut accepted, 5), b"hello");

    accepted.write_all(b"world").unwrap();
    assert_eq!(received(&client, Some(addr), 5), b"world");

    drop(accepted);
    assert_eq!(error(&client).kind, EndpointErrorKind::Closed);
    wait(&client, "Closed", |e| {
        matches!(e, Event::Closed).then_some(())
    });
}

#[test]
fn a_refused_connection_fails_with_io() {
    let addr = TcpListener::bind(any_port()).unwrap().local_addr().unwrap();
    let client = spawn::<TcpClientDriver>(TcpClientSpec::new(addr.to_string()), noop());
    let error = error(&client);
    assert_eq!(error.kind, EndpointErrorKind::Io, "{}", error.message);
}

#[test]
fn a_bad_client_address_is_invalid_config() {
    let client = spawn::<TcpClientDriver>(TcpClientSpec::new("no port here"), noop());
    let error = error(&client);
    assert_eq!(
        error.kind,
        EndpointErrorKind::InvalidConfig,
        "{}",
        error.message
    );
}

#[test]
fn udp_sends_to_the_default_or_given_peer_and_reports_senders() {
    let peer = UdpSocket::bind(any_port()).unwrap();
    peer.set_read_timeout(Some(WITHIN)).unwrap();
    let other = UdpSocket::bind(any_port()).unwrap();
    other.set_read_timeout(Some(WITHIN)).unwrap();
    let other_addr = other.local_addr().unwrap();

    let spec = UdpSpec {
        bind: any_port(),
        default_peer: Some(peer.local_addr().unwrap()),
    };
    let udp = spawn::<UdpDriver>(spec, noop());
    let addr = bound(&udp);

    udp.send(Command::Send(Frame::new(&b"ping"[..]))).unwrap();
    let mut buf = [0; 16];
    let (n, from) = peer.recv_from(&mut buf).unwrap();
    assert_eq!((&buf[..n], from), (&b"ping"[..], addr));

    udp.send(Command::Send(Frame::with_peer(other_addr, &b"other"[..])))
        .unwrap();
    let (n, _) = other.recv_from(&mut buf).unwrap();
    assert_eq!(&buf[..n], b"other");

    other.send_to(b"pong", addr).unwrap();
    assert_eq!(received(&udp, Some(other_addr), 4), b"pong");

    udp.close_and_join();
    UdpSocket::bind(addr).expect("the port is free after close");
}

#[test]
fn udp_without_a_peer_reports_an_error_and_keeps_running() {
    let udp = spawn::<UdpDriver>(
        UdpSpec {
            bind: any_port(),
            default_peer: None,
        },
        noop(),
    );
    let addr = bound(&udp);
    udp.send(Command::Send(Frame::new(&b"lost"[..]))).unwrap();
    assert_eq!(error(&udp).kind, EndpointErrorKind::InvalidConfig);

    let sender = UdpSocket::bind(any_port()).unwrap();
    sender.send_to(b"still", addr).unwrap();
    assert_eq!(received(&udp, None, 5), b"still");
}
