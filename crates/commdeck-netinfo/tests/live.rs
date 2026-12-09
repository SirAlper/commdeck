//! The real socket table: sockets this test opens are listed with this process's id.

use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};

use commdeck_netinfo::{Protocol, Socket, TcpState, sockets};

fn find(all: &[Socket], protocol: Protocol, local: SocketAddr) -> Option<&Socket> {
    all.iter()
        .find(|s| s.protocol == protocol && s.local == local)
}

#[test]
fn lists_this_process_sockets() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let server = listener.local_addr().unwrap();
    let client = TcpStream::connect(server).unwrap();
    let (_accepted, _) = listener.accept().unwrap();
    let udp = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let listener6 = TcpListener::bind((Ipv6Addr::LOCALHOST, 0)).ok();

    let all = sockets().unwrap();
    let me = Some(std::process::id());

    let s = find(&all, Protocol::Tcp, server)
        .filter(|s| s.state == Some(TcpState::Listen))
        .unwrap_or_else(|| panic!("listener {server} missing from {} sockets", all.len()));
    assert_eq!(s.pid, me);
    assert!(s.is_listening());
    assert!(s.process.as_deref().is_some_and(|p| !p.is_empty()));

    let local = client.local_addr().unwrap();
    let s = find(&all, Protocol::Tcp, local).unwrap_or_else(|| panic!("client {local} missing"));
    assert_eq!(
        (s.remote, s.state, s.pid),
        (Some(server), Some(TcpState::Established), me)
    );

    let local = udp.local_addr().unwrap();
    let s = find(&all, Protocol::Udp, local).unwrap_or_else(|| panic!("udp {local} missing"));
    assert_eq!((s.remote, s.state, s.pid), (None, None, me));

    if let Some(listener6) = listener6 {
        let local = listener6.local_addr().unwrap();
        let s = find(&all, Protocol::Tcp, local)
            .unwrap_or_else(|| panic!("IPv6 listener {local} missing"));
        assert_eq!(s.pid, me);
    }

    let mut unique = all.clone();
    unique.sort_by_key(|s| format!("{s:?}"));
    unique.dedup();
    assert_eq!(unique.len(), all.len(), "no duplicates");
}
