//! End to end: the TCP/UDP tool, driven through its UI, against plain sockets on loopback.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::time::{Duration, Instant};

use commdeck::CommDeckApp;
use commdeck::app::Module;
use commdeck::log::Direction;
use commdeck::net_tool::NetMode;
use commdeck::terminal::ConnectionState;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

fn harness(mode: NetMode, setup: impl FnOnce(&mut CommDeckApp)) -> Harness<'static, CommDeckApp> {
    let mut app = CommDeckApp {
        module: Module::TcpUdp,
        ..CommDeckApp::default()
    };
    app.net.form.mode = mode;
    setup(&mut app);
    let mut harness = Harness::new_ui_state(|ui, app: &mut CommDeckApp| app.ui(ui), app);
    harness.step();
    harness
}

/// Steps the UI until `done` holds, or fails after 5 s.
fn step_until<T>(
    harness: &mut Harness<'_, CommDeckApp>,
    what: &str,
    done: impl Fn(&CommDeckApp) -> Option<T>,
) -> T {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(found) = done(harness.state()) {
            return found;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for {what}: {:?}",
            harness.state().net
        );
        harness.step();
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn received(app: &CommDeckApp) -> Vec<u8> {
    app.net
        .log
        .entries()
        .iter()
        .filter(|e| e.direction == Direction::Rx)
        .flat_map(|e| e.data.iter().copied())
        .collect()
}

#[test]
fn a_server_started_from_the_ui_talks_to_a_client_and_frees_its_port() {
    let mut harness = harness(NetMode::TcpServer, |app| {
        app.net.form.server_bind = "127.0.0.1:0".to_owned()
    });
    harness.get_by_label("Start").click();
    let addr = step_until(&mut harness, "the bound address", |app| app.net.bound());

    let mut client = TcpStream::connect(addr).unwrap();
    client
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let me = client.local_addr().unwrap();
    step_until(&mut harness, "the client", |app| {
        app.net.peers().contains(&me).then_some(())
    });
    harness.get_by_label(&format!("Listening on {addr}; 1 client(s)"));

    harness.state_mut().net.send.text = "hi".to_owned();
    harness.step();
    harness.get_by_label("Send").click();
    harness.step();
    let mut buf = [0; 4];
    client.read_exact(&mut buf).unwrap();
    assert_eq!(&buf, b"hi\r\n");

    client.write_all(b"yo").unwrap();
    step_until(&mut harness, "the reply", |app| {
        (received(app) == b"yo").then_some(())
    });
    let rx = harness
        .state()
        .net
        .log
        .entries()
        .iter()
        .find(|e| e.direction == Direction::Rx)
        .cloned();
    assert_eq!(rx.and_then(|e| e.peer), Some(me));

    harness.get_by_label("Stop").click();
    step_until(&mut harness, "the stop", |app| {
        (app.net.state() == ConnectionState::Closed).then_some(())
    });
    TcpListener::bind(addr).expect("the port is free after Stop");
}

#[test]
fn a_client_started_from_the_ui_reaches_a_server() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let addr = listener.local_addr().unwrap();
    let mut harness = harness(NetMode::TcpClient, |app| {
        app.net.form.client_remote = addr.to_string()
    });
    harness.get_by_label("Start").click();
    step_until(&mut harness, "the start", |app| {
        (app.net.state() != ConnectionState::Closed).then_some(())
    });
    listener.set_nonblocking(false).unwrap();
    let (mut accepted, _) = listener.accept().unwrap();
    step_until(&mut harness, "the connection", |app| {
        (app.net.state() == ConnectionState::Open).then_some(())
    });

    accepted.write_all(b"welcome").unwrap();
    step_until(&mut harness, "the greeting", |app| {
        (received(app) == b"welcome").then_some(())
    });

    drop(accepted);
    step_until(&mut harness, "the close", |app| {
        (app.net.state() == ConnectionState::Closed).then_some(())
    });
    assert!(
        harness
            .state()
            .net
            .error()
            .is_some_and(|e| e.contains("closed the connection"))
    );
}

#[test]
fn udp_replies_to_a_sender_picked_from_the_peers() {
    let mut harness = harness(NetMode::Udp, |app| {
        app.net.form.udp_bind = "127.0.0.1:0".to_owned()
    });
    harness.get_by_label("Start").click();
    let addr: SocketAddr = step_until(&mut harness, "the bound address", |app| app.net.bound());

    let peer = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    peer.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    peer.send_to(b"ping", addr).unwrap();
    let from = peer.local_addr().unwrap();
    step_until(&mut harness, "the sender", |app| {
        app.net.peers().contains(&from).then_some(())
    });

    harness.state_mut().net.target = Some(from);
    harness.state_mut().net.send.text = "pong".to_owned();
    harness.step();
    harness.get_by_label("Send").click();
    harness.step();
    let mut buf = [0; 16];
    let (n, sender) = peer.recv_from(&mut buf).unwrap();
    assert_eq!((&buf[..n], sender), (&b"pong\r\n"[..], addr));
}
