//! Bridges: two endpoints joined on a thread of their own (ADR-0001).
//!
//! What side A receives goes to side B without a peer or topic (a TCP server sends it to every
//! client, an MQTT endpoint to its publish topic), and what B receives goes to A. If either side closes, the bridge stops and
//! closes the other. A TCP client leaving does not close the serial side.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;

use crossbeam_channel::{Receiver, Sender, select};

use crate::{Command, Driver, EndpointHandle, Event, Frame, Status, Waker, spawn};

/// How many recent errors a bridge keeps.
pub const KEPT_ERRORS: usize = 5;

/// What a bridge has done so far.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BridgeStats {
    /// The bridge thread is running.
    pub running: bool,
    /// Side A is open.
    pub a_open: bool,
    /// Side B is open.
    pub b_open: bool,
    /// Bytes A received that B sent on.
    pub a_to_b: u64,
    /// Bytes B received that A sent on.
    pub b_to_a: u64,
    /// Bytes A received while B could not take them: B not open yet, or a server without
    /// clients.
    pub discarded: u64,
    /// B's local address, once bound.
    pub b_bound: Option<SocketAddr>,
    /// B's connected peers.
    pub b_peers: Vec<SocketAddr>,
    /// The last errors, oldest first, each prefixed with its side's name.
    pub errors: Vec<String>,
}

impl BridgeStats {
    /// Whether data from A has nowhere to go: B is not open yet, or B is a server (it reported
    /// a bound address) with no peer connected. An endpoint without peers (MQTT) always takes it.
    fn b_cannot_take_data(&self) -> bool {
        !self.b_open || (self.b_bound.is_some() && self.b_peers.is_empty())
    }

    fn error(&mut self, side: &str, message: &str) {
        if self.errors.len() == KEPT_ERRORS {
            self.errors.remove(0);
        }
        self.errors.push(format!("{side}: {message}"));
    }
}

/// A running bridge. Dropping it stops the bridge and joins its thread and both
/// endpoint threads.
#[derive(Debug)]
pub struct BridgeHandle {
    stop: Option<Sender<()>>,
    stats: Arc<Mutex<BridgeStats>>,
    thread: Option<JoinHandle<()>>,
}

impl BridgeHandle {
    /// A copy of the bridge's counters and state.
    pub fn stats(&self) -> BridgeStats {
        self.stats
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Stops the bridge and waits for every thread it started.
    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        // Dropping the sender wakes the bridge thread.
        self.stop.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for BridgeHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Starts a bridge between an endpoint of driver `A` and one of driver `B`. `names` label
/// the sides in errors (e.g. `["serial", "TCP"]`); `waker` runs whenever the stats change.
pub fn spawn_bridge<A: Driver, B: Driver>(
    a: A::Spec,
    b: B::Spec,
    names: [&'static str; 2],
    waker: Waker,
) -> BridgeHandle {
    let (stop, stopped) = crossbeam_channel::bounded::<()>(0);
    let stats = Arc::new(Mutex::new(BridgeStats {
        running: true,
        ..BridgeStats::default()
    }));
    let shared = Arc::clone(&stats);
    let spawned = std::thread::Builder::new()
        .name("bridge".to_owned())
        .spawn(move || {
            let quiet: Waker = Arc::new(|| {});
            let a = spawn::<A>(a, Arc::clone(&quiet));
            let b = spawn::<B>(b, quiet);
            run(&a, &b, &stopped, &shared, names, &waker);
            a.close_and_join();
            b.close_and_join();
            lock(&shared).running = false;
            waker();
        });
    let thread = match spawned {
        Ok(thread) => Some(thread),
        Err(error) => {
            let mut stats = lock(&stats);
            stats.running = false;
            stats.error("bridge", &format!("could not start its thread: {error}"));
            None
        }
    };
    BridgeHandle {
        stop: Some(stop),
        stats,
        thread,
    }
}

fn lock(stats: &Mutex<BridgeStats>) -> std::sync::MutexGuard<'_, BridgeStats> {
    stats.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    A,
    B,
}

fn run(
    a: &EndpointHandle,
    b: &EndpointHandle,
    stopped: &Receiver<()>,
    stats: &Mutex<BridgeStats>,
    names: [&'static str; 2],
    waker: &Waker,
) {
    loop {
        let (side, event) = select! {
            recv(stopped) -> _ => return,
            recv(a.events()) -> event => (Side::A, event),
            recv(b.events()) -> event => (Side::B, event),
        };
        let (other, name) = match side {
            Side::A => (b, names[0]),
            Side::B => (a, names[1]),
        };
        let Ok(event) = event else {
            // The endpoint thread ended without a Closed event (it always sends one).
            return;
        };
        let closed = handle(side, event, other, name, &mut lock(stats));
        waker();
        if closed {
            return;
        }
    }
}

/// Applies one event; returns whether the bridge must stop.
fn handle(
    side: Side,
    event: Event,
    other: &EndpointHandle,
    name: &str,
    stats: &mut BridgeStats,
) -> bool {
    match event {
        Event::Opened => match side {
            Side::A => stats.a_open = true,
            Side::B => stats.b_open = true,
        },
        Event::Rx(chunk) => {
            if side == Side::A && stats.b_cannot_take_data() {
                stats.discarded += chunk.value.data.len() as u64;
            } else if let Err(error) = other.send(Command::Send(Frame::new(chunk.value.data))) {
                stats.error(name, &error.message);
            }
        }
        Event::Tx(chunk) => {
            let len = chunk.value.data.len() as u64;
            match side {
                Side::A => stats.b_to_a += len,
                Side::B => stats.a_to_b += len,
            }
        }
        Event::Status(Status::Bound(addr)) if side == Side::B => stats.b_bound = Some(addr),
        Event::Status(Status::PeerConnected(peer)) if side == Side::B => {
            if !stats.b_peers.contains(&peer) {
                stats.b_peers.push(peer);
            }
        }
        Event::Status(Status::PeerDisconnected(peer)) if side == Side::B => {
            stats.b_peers.retain(|p| *p != peer);
        }
        Event::Status(_) => {}
        Event::Error(error) => stats.error(name, &error.message),
        Event::Closed => {
            match side {
                Side::A => stats.a_open = false,
                Side::B => stats.b_open = false,
            }
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::{Ipv4Addr, TcpStream};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    use super::*;
    use crate::net::{TcpServerDriver, TcpServerSpec};
    use crate::testkit::{MockDriver, MockSpec};
    use crate::{EndpointError, EndpointErrorKind};

    fn until<T>(what: &str, mut check: impl FnMut() -> Option<T>) -> T {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(found) = check() {
                return found;
            }
            assert!(Instant::now() < deadline, "timed out waiting for {what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn server() -> TcpServerSpec {
        TcpServerSpec {
            bind: (Ipv4Addr::LOCALHOST, 0).into(),
        }
    }

    #[test]
    fn forwards_both_ways_and_counts() {
        let gate = Arc::new(AtomicBool::new(false));
        let device = MockSpec {
            reads: [b"hello ".to_vec(), b"client".to_vec()].into(),
            gate: Some(Arc::clone(&gate)),
            ..MockSpec::default()
        };
        let sent = Arc::clone(&device.sent);
        let bridge = spawn_bridge::<MockDriver, TcpServerDriver>(
            device,
            server(),
            ["mock", "TCP"],
            Arc::new(|| {}),
        );
        let addr = until("the bind", || bridge.stats().b_bound);
        let mut client = TcpStream::connect(addr).unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        until("the client", || {
            (!bridge.stats().b_peers.is_empty()).then_some(())
        });

        gate.store(true, Ordering::SeqCst);
        let mut buf = [0; 12];
        client.read_exact(&mut buf).unwrap();
        assert_eq!(&buf, b"hello client");

        client.write_all(b"to device").unwrap();
        until("the device write", || {
            let sent = sent.lock().unwrap().concat();
            (sent == b"to device").then_some(())
        });
        let stats = until("the counters", || {
            let s = bridge.stats();
            (s.a_to_b == 12 && s.b_to_a == 9).then_some(s)
        });
        assert!(stats.running && stats.a_open && stats.b_open);
        assert_eq!(stats.discarded, 0);

        bridge.stop();
        TcpStream::connect(addr).expect_err("the server is gone after stop");
    }

    #[test]
    fn device_data_without_clients_is_discarded() {
        let device = MockSpec {
            reads: [b"lost".to_vec()].into(),
            ..MockSpec::default()
        };
        let bridge = spawn_bridge::<MockDriver, TcpServerDriver>(
            device,
            server(),
            ["mock", "TCP"],
            Arc::new(|| {}),
        );
        let stats = until("the discard", || {
            let s = bridge.stats();
            (s.discarded == 4).then_some(s)
        });
        assert!(stats.errors.is_empty(), "{:?}", stats.errors);
    }

    #[test]
    fn an_endpoint_without_peers_gets_data_once_open() {
        // Like MQTT: B reports no bound address and no peers, and still takes A's data.
        let gate = Arc::new(AtomicBool::new(false));
        let device = MockSpec {
            reads: [b"to the topic".to_vec()].into(),
            gate: Some(Arc::clone(&gate)),
            ..MockSpec::default()
        };
        let sink = MockSpec::default();
        let sent = Arc::clone(&sink.sent);
        let bridge =
            spawn_bridge::<MockDriver, MockDriver>(device, sink, ["mock", "sink"], Arc::new(|| {}));
        until("both sides open", || {
            let s = bridge.stats();
            (s.a_open && s.b_open).then_some(())
        });
        gate.store(true, Ordering::SeqCst);
        let stats = until("the forward", || {
            let s = bridge.stats();
            (s.a_to_b == 12).then_some(s)
        });
        assert_eq!(stats.discarded, 0);
        assert_eq!(
            *sent.lock().unwrap_or_else(PoisonError::into_inner),
            vec![b"to the topic".to_vec()]
        );
    }

    #[test]
    fn a_side_closing_stops_the_bridge() {
        let device = MockSpec {
            fail_poll_when_done: Some(EndpointError::new(EndpointErrorKind::Io, "unplugged")),
            ..MockSpec::default()
        };
        let bridge = spawn_bridge::<MockDriver, TcpServerDriver>(
            device,
            server(),
            ["serial", "TCP"],
            Arc::new(|| {}),
        );
        let stats = until("the stop", || {
            let s = bridge.stats();
            (!s.running).then_some(s)
        });
        assert!(!stats.a_open);
        assert_eq!(stats.errors, ["serial: unplugged"]);
    }

    #[test]
    fn keeps_the_last_errors() {
        let mut stats = BridgeStats::default();
        for i in 0..8 {
            stats.error("x", &i.to_string());
        }
        assert_eq!(stats.errors, ["x: 3", "x: 4", "x: 5", "x: 6", "x: 7"]);
    }
}
