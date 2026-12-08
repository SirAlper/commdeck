//! Endpoint threads: [`spawn`] and [`EndpointHandle`] (ADR-0001).

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use crossbeam_channel::{Receiver, Sender, TryRecvError, TrySendError};

use crate::{Command, Driver, EndpointError, EndpointErrorKind, Event, Stamped, Status};

/// How long one [`Driver::poll`] may wait (architecture §3).
pub const POLL_BUDGET: Duration = Duration::from_millis(20);

/// The default capacity of an endpoint's event channel.
pub const EVENT_CAPACITY: usize = 4096;

/// Called after each batch of events, e.g. to ask the UI to repaint.
pub type Waker = Arc<dyn Fn() + Send + Sync>;

static LIVE_THREADS: AtomicUsize = AtomicUsize::new(0);

/// The number of endpoint threads running now (for tests and diagnostics).
pub fn live_endpoint_threads() -> usize {
    LIVE_THREADS.load(Ordering::SeqCst)
}

/// Counts the thread as live for as long as it exists.
struct LiveGuard;

impl LiveGuard {
    fn new() -> Self {
        LIVE_THREADS.fetch_add(1, Ordering::SeqCst);
        LiveGuard
    }
}

impl Drop for LiveGuard {
    fn drop(&mut self) {
        LIVE_THREADS.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Starts an endpoint: moves `spec` to a new thread, opens the driver there and runs it until
/// [`Command::Close`], until the handle is dropped, or until opening or polling fails.
pub fn spawn<D: Driver>(spec: D::Spec, waker: Waker) -> EndpointHandle {
    spawn_with_capacity::<D>(spec, waker, EVENT_CAPACITY)
}

/// [`spawn`] with an event channel of `capacity` events (at least 1).
pub fn spawn_with_capacity<D: Driver>(
    spec: D::Spec,
    waker: Waker,
    capacity: usize,
) -> EndpointHandle {
    let (commands, command_rx) = crossbeam_channel::unbounded();
    let (event_tx, events) = crossbeam_channel::bounded(capacity.max(1));
    let publisher = Publisher {
        tx: event_tx,
        oldest: events.clone(),
        dropped: 0,
        waker,
    };
    let live = LiveGuard::new();
    let thread = std::thread::Builder::new()
        .name("commdeck-endpoint".into())
        .spawn(move || {
            let _live = live;
            run::<D>(spec, &command_rx, publisher);
        });
    match thread {
        Ok(thread) => EndpointHandle {
            commands,
            events,
            thread: Some(thread),
        },
        Err(error) => {
            // The OS refused a thread: report it as a closed endpoint.
            let (tx, events) = crossbeam_channel::bounded(2);
            let _ = tx.send(Event::Error(EndpointError::new(
                EndpointErrorKind::Backend,
                format!("starting the endpoint thread failed: {error}"),
            )));
            let _ = tx.send(Event::Closed);
            EndpointHandle {
                commands,
                events,
                thread: None,
            }
        }
    }
}

/// The endpoint thread's side of the event channel.
struct Publisher {
    tx: Sender<Event>,
    /// A receiver of the same channel, used to drop the oldest event when it is full.
    oldest: Receiver<Event>,
    dropped: u64,
    waker: Waker,
}

impl Publisher {
    /// Queues `event`, dropping the oldest queued events if the channel is full.
    fn push(&mut self, mut event: Event) {
        loop {
            match self.tx.try_send(event) {
                Ok(()) => return,
                Err(TrySendError::Full(back)) => {
                    if self.oldest.try_recv().is_ok() {
                        self.dropped += 1;
                    }
                    event = back;
                }
                Err(TrySendError::Disconnected(_)) => return,
            }
        }
    }

    /// Queues a batch, reports drops when there is room, and wakes the user if anything was queued.
    fn publish(&mut self, events: impl IntoIterator<Item = Event>) {
        let mut any = false;
        for event in events {
            self.push(event);
            any = true;
        }
        // The drop report never evicts data: it waits until the user has made room.
        if self.dropped > 0
            && self
                .tx
                .try_send(Event::Status(Status::Dropped(self.dropped)))
                .is_ok()
        {
            self.dropped = 0;
            any = true;
        }
        if any {
            (self.waker)();
        }
    }
}

fn crashed(what: &str) -> EndpointError {
    EndpointError::new(
        EndpointErrorKind::Crashed,
        format!("the driver panicked in {what}"),
    )
}

/// The endpoint thread: open, then poll and serve commands until told to stop.
fn run<D: Driver>(spec: D::Spec, commands: &Receiver<Command>, mut publisher: Publisher) {
    let mut driver = match catch_unwind(AssertUnwindSafe(|| D::open(spec))) {
        Ok(Ok(driver)) => driver,
        Ok(Err(error)) => {
            tracing::warn!(%error, "endpoint failed to open");
            publisher.publish([Event::Error(error), Event::Closed]);
            return;
        }
        Err(_) => {
            publisher.publish([Event::Error(crashed("open")), Event::Closed]);
            return;
        }
    };
    tracing::info!("endpoint opened");
    publisher.publish([Event::Opened]);

    let mut out = Vec::new();
    let end = 'run: loop {
        out.clear();
        match catch_unwind(AssertUnwindSafe(|| driver.poll(POLL_BUDGET, &mut out))) {
            // An empty batch still gives a pending drop report its chance.
            Ok(Ok(())) => publisher.publish(out.drain(..)),
            Ok(Err(error)) => {
                publisher.publish(out.drain(..));
                tracing::warn!(%error, "endpoint failed");
                break 'run Some(error);
            }
            Err(_) => break 'run Some(crashed("poll")),
        }
        loop {
            let command = match commands.try_recv() {
                Ok(command) => command,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => break 'run None,
            };
            let event = match command {
                Command::Close => break 'run None,
                Command::Send(frame) => {
                    match catch_unwind(AssertUnwindSafe(|| driver.send(&frame))) {
                        Ok(Ok(())) => Event::Tx(Stamped::now(frame)),
                        Ok(Err(error)) => Event::Error(error),
                        Err(_) => break 'run Some(crashed("send")),
                    }
                }
                Command::Control(control) => {
                    match catch_unwind(AssertUnwindSafe(|| driver.control(control))) {
                        Ok(Ok(())) => continue,
                        Ok(Err(error)) => Event::Error(error),
                        Err(_) => break 'run Some(crashed("control")),
                    }
                }
            };
            publisher.publish([event]);
        }
    };
    // Drop the driver (and any C++ object it holds) here, on its own thread.
    let dropped = catch_unwind(AssertUnwindSafe(move || drop(driver)));
    let mut last = Vec::new();
    if let Some(error) = end {
        last.push(Event::Error(error));
    }
    if dropped.is_err() {
        last.push(Event::Error(crashed("drop")));
    }
    last.push(Event::Closed);
    tracing::info!("endpoint closed");
    publisher.publish(last);
}

/// The user's side of an endpoint. Dropping it closes the endpoint and waits for its thread.
#[derive(Debug)]
pub struct EndpointHandle {
    commands: Sender<Command>,
    events: Receiver<Event>,
    thread: Option<JoinHandle<()>>,
}

impl EndpointHandle {
    /// Sends a command to the endpoint.
    ///
    /// # Errors
    ///
    /// [`EndpointErrorKind::Closed`](crate::EndpointErrorKind::Closed) if the endpoint has ended.
    pub fn send(&self, command: Command) -> Result<(), EndpointError> {
        let ended = self.thread.as_ref().is_none_or(JoinHandle::is_finished);
        if ended {
            return Err(EndpointError::new(
                EndpointErrorKind::Closed,
                "the endpoint is closed",
            ));
        }
        self.commands
            .send(command)
            .map_err(|_| EndpointError::new(EndpointErrorKind::Closed, "the endpoint is closed"))
    }

    /// The endpoint's events, oldest first. [`Event::Closed`] is the last one.
    pub fn events(&self) -> &Receiver<Event> {
        &self.events
    }

    /// Closes the endpoint and waits for its thread to end.
    pub fn close_and_join(mut self) {
        self.shut_down();
    }

    fn shut_down(&mut self) {
        if let Some(thread) = self.thread.take() {
            let _ = self.commands.send(Command::Close);
            // Panics are caught inside the thread; an error here would only be a panic in the
            // runtime itself, which has nothing left to report to.
            let _ = thread.join();
        }
    }
}

impl Drop for EndpointHandle {
    fn drop(&mut self) {
        self.shut_down();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use super::*;
    use crate::testkit::{MockDriver, MockSpec};
    use crate::{EndpointErrorKind, Frame, Status};

    fn no_wake() -> Waker {
        Arc::new(|| {})
    }

    /// Collects events until `Closed` or `within` passes.
    fn collect_until_closed(handle: &EndpointHandle, within: Duration) -> Vec<Event> {
        let deadline = Instant::now() + within;
        let mut events = Vec::new();
        while Instant::now() < deadline {
            if let Ok(event) = handle.events().recv_timeout(Duration::from_millis(10)) {
                let closed = event == Event::Closed;
                events.push(event);
                if closed {
                    break;
                }
            }
        }
        events
    }

    fn next_event(handle: &EndpointHandle) -> Event {
        handle
            .events()
            .recv_timeout(Duration::from_secs(5))
            .expect("an event within 5 s")
    }

    fn rx_data(event: &Event) -> Option<Vec<u8>> {
        match event {
            Event::Rx(stamped) => Some(stamped.value.data.to_vec()),
            _ => None,
        }
    }

    #[test]
    fn opens_then_delivers_reads_in_order() {
        let spec = MockSpec {
            reads: [b"one".to_vec(), b"two".to_vec()].into(),
            ..Default::default()
        };
        let handle = spawn::<MockDriver>(spec, no_wake());
        assert_eq!(next_event(&handle), Event::Opened);
        assert_eq!(
            rx_data(&next_event(&handle)).as_deref(),
            Some(b"one".as_slice())
        );
        assert_eq!(
            rx_data(&next_event(&handle)).as_deref(),
            Some(b"two".as_slice())
        );
    }

    #[test]
    fn send_reaches_the_driver_and_comes_back_as_tx() {
        let sent = Arc::new(Mutex::new(Vec::new()));
        let handle = spawn::<MockDriver>(
            MockSpec {
                sent: Arc::clone(&sent),
                ..Default::default()
            },
            no_wake(),
        );
        assert_eq!(next_event(&handle), Event::Opened);
        handle
            .send(Command::Send(Frame::new(&b"ping"[..])))
            .unwrap();
        match next_event(&handle) {
            Event::Tx(stamped) => assert_eq!(stamped.value.data.as_ref(), b"ping"),
            other => panic!("expected Tx, got {other:?}"),
        }
        assert_eq!(*sent.lock().unwrap(), vec![b"ping".to_vec()]);
    }

    #[test]
    fn close_ends_the_thread_with_closed() {
        let handle = spawn::<MockDriver>(MockSpec::default(), no_wake());
        assert_eq!(next_event(&handle), Event::Opened);
        handle.send(Command::Close).unwrap();
        let events = collect_until_closed(&handle, Duration::from_secs(5));
        assert_eq!(events.last(), Some(&Event::Closed));
        let receiver = handle.events().clone();
        handle.close_and_join();
        // The thread has ended and dropped its sender.
        assert!(receiver.recv_timeout(Duration::from_millis(1)).is_err());
        assert!(matches!(
            receiver.try_recv(),
            Err(crossbeam_channel::TryRecvError::Disconnected)
        ));
    }

    #[test]
    fn dropping_the_handle_joins_the_thread() {
        let handle = spawn::<MockDriver>(MockSpec::default(), no_wake());
        assert_eq!(next_event(&handle), Event::Opened);
        let events = handle.events().clone();
        drop(handle);
        // The thread has ended: its last event is `Closed`, and the channel is disconnected.
        let rest: Vec<Event> = events.try_iter().collect();
        assert_eq!(rest.last(), Some(&Event::Closed));
    }

    #[test]
    fn a_failed_open_reports_the_error_then_closes() {
        let error = EndpointError::new(EndpointErrorKind::NotFound, "no such port");
        let handle = spawn::<MockDriver>(
            MockSpec {
                fail_open: Some(error.clone()),
                ..Default::default()
            },
            no_wake(),
        );
        let events = collect_until_closed(&handle, Duration::from_secs(5));
        assert_eq!(events, vec![Event::Error(error), Event::Closed]);
    }

    #[test]
    fn a_failed_poll_reports_the_error_then_closes() {
        let error = EndpointError::new(EndpointErrorKind::Io, "device unplugged");
        let spec = MockSpec {
            fail_poll_when_done: Some(error.clone()),
            ..Default::default()
        };
        let handle = spawn::<MockDriver>(spec, no_wake());
        let events = collect_until_closed(&handle, Duration::from_secs(5));
        assert_eq!(
            events,
            vec![Event::Opened, Event::Error(error), Event::Closed]
        );
    }

    #[test]
    fn a_driver_panic_becomes_a_crashed_error_and_the_process_lives() {
        let handle = spawn::<MockDriver>(
            MockSpec {
                panic_when_done: true,
                ..Default::default()
            },
            no_wake(),
        );
        let events = collect_until_closed(&handle, Duration::from_secs(5));
        assert_eq!(events.first(), Some(&Event::Opened));
        assert!(
            matches!(events.get(1), Some(Event::Error(e)) if e.kind == EndpointErrorKind::Crashed),
            "{events:?}"
        );
        assert_eq!(events.last(), Some(&Event::Closed));
    }

    #[test]
    fn a_slow_consumer_loses_the_oldest_events_and_is_told_how_many() {
        let reads: Vec<Vec<u8>> = (0u8..50).map(|i| vec![i]).collect();
        let spec = MockSpec {
            reads: reads.into(),
            ..Default::default()
        };
        let handle = spawn_with_capacity::<MockDriver>(spec, no_wake(), 8);
        // Let the endpoint run ahead without reading.
        std::thread::sleep(Duration::from_millis(300));
        let mut events: Vec<Event> = handle.events().try_iter().collect();
        assert!(
            events.len() <= 8,
            "{} events in a channel of 8",
            events.len()
        );
        // Once there is room, the drop report follows.
        events.push(next_event(&handle));
        let dropped: u64 = events
            .iter()
            .filter_map(|e| match e {
                Event::Status(Status::Dropped(n)) => Some(*n),
                _ => None,
            })
            .sum();
        assert_eq!(
            dropped
                + events
                    .iter()
                    .filter(|e| matches!(e, Event::Rx(_) | Event::Opened))
                    .count() as u64,
            51,
            "{events:?}"
        );
        // The newest read is kept.
        assert!(
            events.iter().any(|e| rx_data(e) == Some(vec![49])),
            "{events:?}"
        );
    }

    #[test]
    fn the_waker_is_called() {
        let calls = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&calls);
        let waker: Waker = Arc::new(move || {
            counter.fetch_add(1, Ordering::Relaxed);
        });
        let handle = spawn::<MockDriver>(
            MockSpec {
                reads: [b"x".to_vec()].into(),
                ..Default::default()
            },
            waker,
        );
        assert_eq!(next_event(&handle), Event::Opened);
        let _ = next_event(&handle);
        assert!(calls.load(Ordering::Relaxed) > 0);
    }
}
