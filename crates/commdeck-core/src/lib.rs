//! The UI-free core of CommDeck.
//!
//! This crate will hold the endpoint specs, the `Driver` trait and its runtime, the bridge
//! engine, framers, profiles and the TCP/UDP drivers. It depends on neither egui nor C++ nor
//! an async runtime: drivers live on their own OS threads (ADR-0001), and the C++ bindings
//! live in their own crates (ADR-0002). It is empty until Milestone 2.
