//! Test helpers: a scripted in-memory driver.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::{Driver, EndpointError, Event, Frame, Stamped};

/// What a [`MockDriver`] does.
#[derive(Debug, Clone, Default)]
pub struct MockSpec {
    /// Fail to open with this error.
    pub fail_open: Option<EndpointError>,
    /// Each poll returns the next of these as one [`Event::Rx`].
    pub reads: VecDeque<Vec<u8>>,
    /// Fail the poll after the reads run out, with this error.
    pub fail_poll_when_done: Option<EndpointError>,
    /// Panic in the poll after the reads run out.
    pub panic_when_done: bool,
    /// Every frame sent is recorded here.
    pub sent: Arc<Mutex<Vec<Vec<u8>>>>,
    /// If set, the reads only start once this is `true`.
    pub gate: Option<Arc<AtomicBool>>,
}

/// A driver that plays a [`MockSpec`].
#[derive(Debug)]
pub struct MockDriver {
    spec: MockSpec,
}

impl Driver for MockDriver {
    type Spec = MockSpec;

    fn open(spec: MockSpec) -> Result<Self, EndpointError> {
        match spec.fail_open.clone() {
            Some(error) => Err(error),
            None => Ok(MockDriver { spec }),
        }
    }

    fn poll(&mut self, budget: Duration, out: &mut Vec<Event>) -> Result<(), EndpointError> {
        if self
            .spec
            .gate
            .as_ref()
            .is_some_and(|gate| !gate.load(Ordering::SeqCst))
        {
            std::thread::sleep(budget.min(Duration::from_millis(2)));
            return Ok(());
        }
        if let Some(data) = self.spec.reads.pop_front() {
            out.push(Event::Rx(Stamped::now(Frame::new(data))));
            return Ok(());
        }
        if let Some(error) = self.spec.fail_poll_when_done.take() {
            return Err(error);
        }
        assert!(!self.spec.panic_when_done, "MockDriver: scripted panic");
        std::thread::sleep(budget.min(Duration::from_millis(2)));
        Ok(())
    }

    fn send(&mut self, frame: &Frame) -> Result<(), EndpointError> {
        if let Ok(mut sent) = self.spec.sent.lock() {
            sent.push(frame.data.to_vec());
        }
        Ok(())
    }
}
