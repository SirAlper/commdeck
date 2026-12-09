//! The UI-free core of CommDeck.
//!
//! Endpoints (serial ports, sockets, later MQTT) are driven by a [`Driver`] that lives on its own
//! OS thread for its whole life ([`spawn`], ADR-0001): drivers may hold `!Send` C++ objects, and
//! only their plain-data `Spec` crosses threads. The UI talks to an endpoint through an
//! [`EndpointHandle`]: commands in, events out over a bounded channel. This crate depends on
//! neither egui nor C++ nor an async runtime.

pub mod bridge;
mod driver;
mod frame;
pub mod net;
pub mod profile;
mod runtime;
#[cfg(any(test, feature = "testkit"))]
pub mod testkit;

pub use driver::{Command, Control, Driver, EndpointError, EndpointErrorKind, Event, Status};
pub use frame::{Frame, MqttMeta, Qos, Stamped};
pub use runtime::{
    EVENT_CAPACITY, EndpointHandle, POLL_BUDGET, Waker, live_endpoint_threads, spawn,
    spawn_with_capacity,
};
